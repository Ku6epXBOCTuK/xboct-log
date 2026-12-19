use std::collections::HashMap;
use xboct_log_core::{AuthError, SourceOperation, UnexpectedError};

use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::cors::{Any, CorsLayer};
use url::Url;
use xboct_log_core::{AppError, UserId};

use crate::{
    AppState,
    auth::{AuthContext, AuthMode, parse_credential},
    contract::{
        OAuthConnectedApp, OAuthConsent, OAuthConsentDecisionInput, OAuthConsentInput,
        OAuthConsentResult, OAuthGrantRevokeInput, OAuthGrants, OAuthRevokeGrantResult,
    },
    error_response,
    oauth::{
        protocol::{
            MCP_SCOPE, validate_pkce_challenge, validate_redirect_uri, validate_redirect_uris,
        },
        store::{self, CodeExchange, DecisionOutcome, RefreshOutcome, StoredClient},
    },
};

const MAX_FORM_BYTES: usize = 64 * 1024;
const METADATA_PATH: &str = "/.well-known/oauth-protected-resource/mcp";

#[derive(Deserialize)]
struct RegisterClientInput {
    redirect_uris: Vec<String>,
    #[serde(default)]
    client_name: Option<String>,
    #[serde(default)]
    token_endpoint_auth_method: Option<String>,
    #[serde(default)]
    grant_types: Option<Vec<String>>,
    #[serde(default)]
    response_types: Option<Vec<String>>,
}

pub(crate) fn router() -> Router<AppState> {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION]);
    Router::new()
        .route(
            "/.well-known/oauth-protected-resource",
            get(protected_resource_metadata),
        )
        .route(METADATA_PATH, get(protected_resource_metadata))
        .route(
            "/.well-known/oauth-authorization-server",
            get(authorization_server_metadata),
        )
        .route("/oauth/register", post(register_client))
        .route("/oauth/authorize", get(authorize))
        .route("/oauth/token", post(token))
        .route("/oauth/revoke", post(revoke))
        .layer(cors)
}

fn no_store_headers() -> [(header::HeaderName, HeaderValue); 2] {
    [
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        (header::PRAGMA, HeaderValue::from_static("no-cache")),
    ]
}

fn json_no_store(status: StatusCode, value: Value) -> Response {
    (status, no_store_headers(), Json(value)).into_response()
}

fn oauth_error(status: StatusCode, code: &str, description: &str) -> Response {
    json_no_store(
        status,
        json!({
            "error": code,
            "error_description": description,
        }),
    )
}

async fn oauth_unavailable(state: &AppState) -> Option<Response> {
    match state.auth.mode().await {
        Ok(AuthMode::Required) => None,
        Ok(AuthMode::Local) => Some(error_response(&AuthError::AuthenticationDisabled.into())),
        Err(error) => Some(error_response(&error)),
    }
}

async fn protected_resource_metadata(State(state): State<AppState>) -> Response {
    if let Some(response) = oauth_unavailable(&state).await {
        return response;
    }
    let origin = &state.oauth.origin;
    json_no_store(
        StatusCode::OK,
        json!({
            "resource": origin.resource(),
            "authorization_servers": [origin.as_str()],
            "scopes_supported": [MCP_SCOPE],
            "bearer_methods_supported": ["header"],
            "resource_name": "xboct-log MCP",
        }),
    )
}

async fn authorization_server_metadata(State(state): State<AppState>) -> Response {
    if let Some(response) = oauth_unavailable(&state).await {
        return response;
    }
    let origin = &state.oauth.origin;
    json_no_store(
        StatusCode::OK,
        json!({
            "issuer": origin.as_str(),
            "authorization_endpoint": origin.absolute("/oauth/authorize"),
            "token_endpoint": origin.absolute("/oauth/token"),
            "registration_endpoint": origin.absolute("/oauth/register"),
            "revocation_endpoint": origin.absolute("/oauth/revoke"),
            "response_types_supported": ["code"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "code_challenge_methods_supported": ["S256"],
            "token_endpoint_auth_methods_supported": ["none"],
            "revocation_endpoint_auth_methods_supported": ["none"],
            "scopes_supported": [MCP_SCOPE],
            "client_id_metadata_document_supported": true,
            "authorization_response_iss_parameter_supported": true,
        }),
    )
}

async fn register_client(State(state): State<AppState>, body: Bytes) -> Response {
    if let Some(response) = oauth_unavailable(&state).await {
        return response;
    }
    if body.len() > MAX_FORM_BYTES {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_client_metadata",
            "registration body is too large",
        );
    }
    let input: RegisterClientInput = match serde_json::from_slice(&body) {
        Ok(input) => input,
        Err(error) => {
            return oauth_error(
                StatusCode::BAD_REQUEST,
                "invalid_client_metadata",
                &format!("registration body is not valid json: {error}"),
            );
        }
    };
    if let Err(message) = validate_redirect_uris(&input.redirect_uris) {
        return oauth_error(StatusCode::BAD_REQUEST, "invalid_redirect_uri", &message);
    }
    let client_name = match input.client_name {
        Some(name) if !name.trim().is_empty() && name.chars().count() <= 128 => {
            name.trim().to_owned()
        }
        Some(_) => {
            return oauth_error(
                StatusCode::BAD_REQUEST,
                "invalid_client_metadata",
                "client_name must be 1 to 128 characters",
            );
        }
        None => "MCP client".to_owned(),
    };
    if let Some(method) = input.token_endpoint_auth_method
        && method != "none"
    {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_client_metadata",
            "only public clients with token_endpoint_auth_method=none are supported",
        );
    }
    if let Some(grant_types) = &input.grant_types
        && (grant_types.is_empty()
            || grant_types
                .iter()
                .any(|kind| kind != "authorization_code" && kind != "refresh_token")
            || !grant_types.iter().any(|kind| kind == "authorization_code"))
    {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_client_metadata",
            "grant_types must include authorization_code",
        );
    }
    if let Some(response_types) = &input.response_types
        && (response_types.len() != 1 || response_types[0] != "code")
    {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_client_metadata",
            "response_types must be [code]",
        );
    }
    let client = match store::insert_client(&state.auth, &client_name, &input.redirect_uris).await {
        Ok(client) => client,
        Err(error) => return error_response(&error),
    };
    let value = json!({
        "client_id": client.client_id,
        "client_id_issued_at": chrono::Utc::now().timestamp(),
        "redirect_uris": client.redirect_uris,
        "client_name": client.client_name,
        "token_endpoint_auth_method": "none",
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
    });
    json_no_store(StatusCode::CREATED, value)
}

async fn resolve_client(state: &AppState, client_id: &str) -> Result<Option<StoredClient>, String> {
    if client_id.starts_with("https://") {
        let metadata = state.oauth.clients.resolve(client_id).await?;
        Ok(Some(StoredClient {
            client_id: metadata.client_id,
            client_name: metadata.client_name,
            redirect_uris: metadata.redirect_uris,
        }))
    } else {
        store::find_client(&state.auth, client_id)
            .await
            .map_err(|error| error.message())
    }
}

fn query_map(uri: &Uri) -> HashMap<String, String> {
    url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
        .into_owned()
        .collect()
}

fn form_map(body: &[u8]) -> HashMap<String, String> {
    url::form_urlencoded::parse(body).into_owned().collect()
}

fn redirect_with(redirect_uri: &str, params: &[(&str, &str)]) -> Result<HeaderValue, String> {
    let mut url = Url::parse(redirect_uri).map_err(|error| error.to_string())?;
    {
        let mut query = url.query_pairs_mut();
        for (name, value) in params {
            query.append_pair(name, value);
        }
    }
    HeaderValue::from_str(url.as_str()).map_err(|error| error.to_string())
}

fn redirect_response(redirect_uri: &str, params: &[(&str, &str)]) -> Response {
    match redirect_with(redirect_uri, params) {
        Ok(location) => {
            let mut response = StatusCode::SEE_OTHER.into_response();
            response.headers_mut().insert(header::LOCATION, location);
            response
        }
        Err(message) => oauth_error(StatusCode::BAD_REQUEST, "invalid_request", &message),
    }
}

fn authorization_error(
    redirect_uri: &str,
    state: &str,
    issuer: &str,
    error: &str,
    description: &str,
) -> Response {
    let mut params = vec![("error", error), ("error_description", description)];
    if !state.is_empty() {
        params.push(("state", state));
    }
    params.push(("iss", issuer));
    redirect_response(redirect_uri, &params)
}

fn encode_query_value(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

async fn authorize(State(state): State<AppState>, headers: HeaderMap, uri: Uri) -> Response {
    if let Some(response) = oauth_unavailable(&state).await {
        return response;
    }
    let params = query_map(&uri);
    let Some(client_id) = params.get("client_id").filter(|value| !value.is_empty()) else {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "client_id is required",
        );
    };
    let Some(redirect_uri) = params
        .get("redirect_uri")
        .filter(|value| !value.is_empty())
        .cloned()
    else {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "redirect_uri is required",
        );
    };
    let client = match resolve_client(&state, client_id).await {
        Ok(Some(client)) => client,
        Ok(None) => {
            return oauth_error(
                StatusCode::BAD_REQUEST,
                "invalid_client",
                "unknown client_id",
            );
        }
        Err(message) => {
            return oauth_error(StatusCode::BAD_REQUEST, "invalid_client", &message);
        }
    };
    if validate_redirect_uri(&redirect_uri).is_err()
        || !client.redirect_uris.contains(&redirect_uri)
    {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "redirect_uri is not registered for this client",
        );
    }
    let oauth_state = params.get("state").map(String::as_str).unwrap_or_default();
    let issuer = state.oauth.origin.as_str();
    if params.get("response_type").map(String::as_str) != Some("code") {
        return authorization_error(
            &redirect_uri,
            oauth_state,
            issuer,
            "unsupported_response_type",
            "response_type must be code",
        );
    }
    let challenge = params
        .get("code_challenge")
        .map(String::as_str)
        .unwrap_or_default();
    if validate_pkce_challenge(challenge).is_err()
        || params.get("code_challenge_method").map(String::as_str) != Some("S256")
    {
        return authorization_error(
            &redirect_uri,
            oauth_state,
            issuer,
            "invalid_request",
            "PKCE with code_challenge_method=S256 is required",
        );
    }
    let scope = params
        .get("scope")
        .map(String::as_str)
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(MCP_SCOPE);
    if scope != MCP_SCOPE {
        return authorization_error(
            &redirect_uri,
            oauth_state,
            issuer,
            "invalid_scope",
            "only the mcp scope is supported",
        );
    }
    let expected_resource = state.oauth.origin.resource();
    if params.get("resource").map(String::as_str) != Some(expected_resource.as_str()) {
        return authorization_error(
            &redirect_uri,
            oauth_state,
            issuer,
            "invalid_target",
            "resource must equal the protected MCP resource",
        );
    }
    let credential = parse_credential(&headers);
    let credential = match &credential {
        Some(credential) => match state.auth.resolve_credential(credential).await {
            Ok(principal) => principal,
            Err(error) => return error_response(&error),
        },
        None => None,
    };
    let Some(credential) = credential else {
        let next = uri
            .path_and_query()
            .map(|value| value.as_str())
            .unwrap_or("/oauth/authorize");
        let location = format!("/login?next={}", encode_query_value(next));
        let Ok(location) = HeaderValue::from_str(&location) else {
            return error_response(&AuthError::CannotBuildLoginRedirect.into());
        };
        let mut response = StatusCode::SEE_OTHER.into_response();
        response.headers_mut().insert(header::LOCATION, location);
        return response;
    };
    let request_id = match store::insert_request(
        &state.auth,
        store::NewRequest {
            user_id: &credential.principal().actor().id,
            client: &client,
            redirect_uri: &redirect_uri,
            scope: MCP_SCOPE,
            resource: &expected_resource,
            state: params.get("state").map(String::as_str),
            code_challenge: challenge,
        },
    )
    .await
    {
        Ok(id) => id,
        Err(error) => return error_response(&error),
    };
    let location = format!(
        "/oauth/consent?request_id={}",
        encode_query_value(&request_id)
    );
    let Ok(location) = HeaderValue::from_str(&location) else {
        return error_response(&AuthError::CannotBuildConsentRedirect.into());
    };
    let mut response = StatusCode::SEE_OTHER.into_response();
    response.headers_mut().insert(header::LOCATION, location);
    response
}

async fn token(State(state): State<AppState>, body: Bytes) -> Response {
    if let Some(response) = oauth_unavailable(&state).await {
        return response;
    }
    if body.len() > MAX_FORM_BYTES {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "token request body is too large",
        );
    }
    let form = form_map(&body);
    if form.contains_key("client_secret") {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_client",
            "client_secret authentication is not supported",
        );
    }
    let Some(client_id) = form.get("client_id").filter(|value| !value.is_empty()) else {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "client_id is required",
        );
    };
    let Some(grant_type) = form.get("grant_type").map(String::as_str) else {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "grant_type is required",
        );
    };
    let expected_resource = state.oauth.origin.resource();
    if form.get("resource").map(String::as_str) != Some(expected_resource.as_str()) {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_target",
            "resource must equal the protected MCP resource",
        );
    }
    let resource = expected_resource.as_str();
    let pair = match grant_type {
        "authorization_code" => {
            let Some(code) = form.get("code").filter(|value| !value.is_empty()) else {
                return oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    "code is required",
                );
            };
            let Some(redirect_uri) = form.get("redirect_uri") else {
                return oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    "redirect_uri is required",
                );
            };
            let Some(verifier) = form.get("code_verifier") else {
                return oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    "code_verifier is required",
                );
            };
            match store::exchange_code(
                &state.auth,
                code,
                client_id,
                redirect_uri,
                verifier,
                resource,
            )
            .await
            {
                Ok(CodeExchange::Issued(pair)) => pair,
                Ok(CodeExchange::InvalidGrant) => {
                    return oauth_error(
                        StatusCode::BAD_REQUEST,
                        "invalid_grant",
                        "authorization code is invalid or expired",
                    );
                }
                Err(error) => return error_response(&error),
            }
        }
        "refresh_token" => {
            let Some(refresh) = form.get("refresh_token").filter(|value| !value.is_empty()) else {
                return oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    "refresh_token is required",
                );
            };
            match store::refresh_tokens(&state.auth, refresh, client_id, resource).await {
                Ok(RefreshOutcome::Issued(pair)) => pair,
                Ok(RefreshOutcome::InvalidGrant) => {
                    return oauth_error(
                        StatusCode::BAD_REQUEST,
                        "invalid_grant",
                        "refresh token is invalid or expired",
                    );
                }
                Err(error) => return error_response(&error),
            }
        }
        _ => {
            return oauth_error(
                StatusCode::BAD_REQUEST,
                "unsupported_grant_type",
                "grant_type must be authorization_code or refresh_token",
            );
        }
    };
    json_no_store(
        StatusCode::OK,
        json!({
            "access_token": pair.access_token,
            "token_type": "Bearer",
            "expires_in": pair.expires_in,
            "refresh_token": pair.refresh_token,
            "scope": MCP_SCOPE,
        }),
    )
}

async fn revoke(State(state): State<AppState>, body: Bytes) -> Response {
    if let Some(response) = oauth_unavailable(&state).await {
        return response;
    }
    if body.len() > MAX_FORM_BYTES {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "revocation request body is too large",
        );
    }
    let form = form_map(&body);
    let Some(token) = form.get("token").filter(|value| !value.is_empty()) else {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "token is required",
        );
    };
    let Some(client_id) = form.get("client_id").filter(|value| !value.is_empty()) else {
        return oauth_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "client_id is required",
        );
    };
    if let Err(error) = store::revoke_token(&state.auth, token, client_id).await {
        return error_response(&error);
    }
    json_no_store(StatusCode::OK, json!({}))
}

fn verify_same_origin(headers: &HeaderMap, origin: &str) -> Result<(), AppError> {
    if let Some(value) = headers.get(header::ORIGIN) {
        let value = value
            .to_str()
            .map_err(|_| AppError::from(AuthError::InvalidOriginHeader))?;
        if !value.eq_ignore_ascii_case(origin) {
            return Err(AuthError::CrossOriginNotAllowed.into());
        }
    }
    Ok(())
}

fn actor_id(auth: &AuthContext) -> Result<UserId, AppError> {
    auth.principal()
        .map(|principal| principal.actor().id.clone())
        .ok_or_else(|| AppError::from(AuthError::SignInRequired))
}

pub(crate) async fn consent(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(error) = verify_same_origin(&headers, state.oauth.origin.as_str()) {
        return error_response(&error);
    }
    let input: OAuthConsentInput = match crate::parse_body(&body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    let user_id = match actor_id(&auth) {
        Ok(user_id) => user_id,
        Err(error) => return error_response(&error),
    };
    let request = match store::pending_request(&state.auth, &input.request_id, &user_id).await {
        Ok(Some(request)) => request,
        Ok(None) => {
            return error_response(&AuthError::OAuthConsentExpired.into());
        }
        Err(error) => return error_response(&error),
    };
    let redirect_host = Url::parse(&request.redirect_uri)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| request.redirect_uri.clone());
    (
        no_store_headers(),
        Json(OAuthConsent {
            request_id: request.id,
            client_name: request.client_name,
            redirect_host,
            scope: request.scope,
            resource: request.resource,
            expires_at: request.expires_at,
        }),
    )
        .into_response()
}

pub(crate) async fn decision(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(error) = verify_same_origin(&headers, state.oauth.origin.as_str()) {
        return error_response(&error);
    }
    let input: OAuthConsentDecisionInput = match crate::parse_body(&body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    let user_id = match actor_id(&auth) {
        Ok(user_id) => user_id,
        Err(error) => return error_response(&error),
    };
    let outcome =
        match store::decide_request(&state.auth, &input.request_id, &user_id, input.allow).await {
            Ok(outcome) => outcome,
            Err(error) => return error_response(&error),
        };
    let (redirect_uri, params): (String, Vec<(String, String)>) = match outcome {
        DecisionOutcome::Allowed { request, code } => {
            let mut params = vec![("code".to_owned(), code)];
            if let Some(value) = request.state.clone() {
                params.push(("state".to_owned(), value));
            }
            params.push(("iss".to_owned(), state.oauth.origin.as_str().to_owned()));
            (request.redirect_uri, params)
        }
        DecisionOutcome::Denied { request } => {
            let mut params = vec![("error".to_owned(), "access_denied".to_owned())];
            if let Some(value) = request.state.clone() {
                params.push(("state".to_owned(), value));
            }
            params.push(("iss".to_owned(), state.oauth.origin.as_str().to_owned()));
            (request.redirect_uri, params)
        }
    };
    let mut url = match Url::parse(&redirect_uri) {
        Ok(url) => url,
        Err(error) => {
            return error_response(&AppError::from(UnexpectedError::Source {
                operation: SourceOperation::BuildConsentUrl,
                source: Box::new(error),
            }));
        }
    };
    url.query_pairs_mut().extend_pairs(params);
    (
        no_store_headers(),
        Json(OAuthConsentResult {
            redirect_to: url.to_string(),
        }),
    )
        .into_response()
}

pub(crate) async fn grants(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    let user_id = match actor_id(&auth) {
        Ok(user_id) => user_id,
        Err(error) => return error_response(&error),
    };
    match store::list_connected_apps(&state.auth, &user_id).await {
        Ok(apps) => (
            no_store_headers(),
            Json(OAuthGrants {
                apps: apps
                    .into_iter()
                    .map(|app| OAuthConnectedApp {
                        client_id: app.client_id,
                        client_name: app.client_name,
                        authorizations: app.authorizations,
                        connected_at: app.connected_at,
                        last_used_at: app.last_used_at,
                    })
                    .collect(),
            }),
        )
            .into_response(),
        Err(error) => error_response(&error),
    }
}

pub(crate) async fn revoke_grants(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(error) = verify_same_origin(&headers, state.oauth.origin.as_str()) {
        return error_response(&error);
    }
    let input: OAuthGrantRevokeInput = match crate::parse_body(&body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    let user_id = match actor_id(&auth) {
        Ok(user_id) => user_id,
        Err(error) => return error_response(&error),
    };
    match store::revoke_user_app_by_id(&state.auth, &user_id, &input.client_id).await {
        Ok(()) => (
            no_store_headers(),
            Json(OAuthRevokeGrantResult { ok: true }),
        )
            .into_response(),
        Err(error) => error_response(&error),
    }
}

pub(crate) fn www_authenticate_header(
    origin: &super::PublicOrigin,
    invalid_token: bool,
) -> HeaderValue {
    let metadata = origin.absolute(METADATA_PATH);
    let value = if invalid_token {
        format!(
            "Bearer error=\"invalid_token\", resource_metadata=\"{metadata}\", scope=\"{MCP_SCOPE}\""
        )
    } else {
        format!("Bearer resource_metadata=\"{metadata}\", scope=\"{MCP_SCOPE}\"")
    };
    HeaderValue::from_str(&value).unwrap_or_else(|_| {
        HeaderValue::from_static(
            "Bearer resource_metadata=\"/.well-known/oauth-protected-resource/mcp\"",
        )
    })
}
