#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::Duration;

use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, HeaderValue, Request, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::post,
};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService,
    session::{SessionStore, local::LocalSessionManager},
};
use xboct_log_core::{
    Access, ActivitySource, AppError, AuthError, CLIENT_HEADER, Config, Db, Events,
    MAX_ATTACHMENT_BASE64_LENGTH, OpsError,
};
use xboct_log_ops::{Ctx, dispatch, metadata};

use crate::accounts::AccountService;
use crate::auth::{AuthContext, AuthMode, AuthService, parse_credential};
use crate::contract::ErrorBody;
use crate::oauth::OAuthRuntime;

pub mod accounts;
pub mod auth;
mod contract;
pub mod mcp;
mod mcp_sessions;
mod mcp_text;
pub mod oauth;
pub use mcp_sessions::SqliteSessionStore;
pub mod openapi;
mod request;
mod routes;
pub mod static_files;

pub use static_files::WebDir;

pub(crate) const HEARTBEAT: Duration = Duration::from_secs(15);
pub(crate) const MAX_REQUEST_BODY_BYTES: usize = MAX_ATTACHMENT_BASE64_LENGTH + 1024 * 1024;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Db>,
    pub config: Arc<Config>,
    pub events: Arc<Events>,
    pub sessions: Arc<dyn SessionStore>,
    pub auth: Arc<AuthService>,
    pub accounts: Arc<AccountService>,
    pub oauth: Arc<OAuthRuntime>,
    pub web: Arc<WebDir>,
    pub instance_id: String,
}

pub fn app(state: AppState, hook_enabled: bool) -> Router {
    let service = mcp_service(&state);
    let web = state.web.clone();
    let auth = state.auth.clone();
    let mcp_auth = (state.auth.clone(), state.oauth.clone());
    let request_policy = request::RequestPolicy::from_public_origin(&state.oauth.origin);
    let protected =
        ops_router()
            .merge(routes::protected_router())
            .layer(middleware::from_fn_with_state(
                auth.clone(),
                require_api_session,
            ));
    let sensitive = routes::sensitive_router()
        .layer(middleware::from_fn_with_state(
            auth.clone(),
            require_api_session,
        ))
        .layer(middleware::map_response(no_store_response));
    let mcp = routes::mcp_router()
        .layer(Extension(service))
        .layer(middleware::from_fn_with_state(
            mcp_auth,
            require_mcp_session,
        ));
    let public = routes::stateless_router()
        .merge(routes::hook_router(hook_enabled))
        .merge(
            routes::auth_context_router()
                .layer(middleware::from_fn_with_state(auth, load_auth_context)),
        )
        .layer(middleware::map_response(no_store_response));
    Router::new()
        .merge(public)
        .merge(oauth::routes::router())
        .merge(protected)
        .merge(sensitive)
        .merge(mcp)
        .with_state(state)
        .fallback(move |method: axum::http::Method, uri: axum::http::Uri| {
            let web = web.clone();
            async move { web.serve(method, uri).await }
        })
        .layer(Extension(request_policy))
}

fn ops_router() -> Router<AppState> {
    let mut router = Router::new();
    for info in metadata().into_iter().filter(|info| !info.webhook) {
        let path = format!("/api/{}", info.name);
        let name = info.name;
        router = router.route(
            &path,
            post(
                move |State(state): State<AppState>,
                      Extension(auth): Extension<AuthContext>,
                      headers: HeaderMap,
                      body: Bytes| async move {
                    let access = match auth.access() {
                        Ok(access) => access,
                        Err(error) => return error_response(&error),
                    };
                    op_endpoint(&state, &headers, access, &body, name).await
                },
            ),
        );
    }
    router.layer(DefaultBodyLimit::max(MAX_REQUEST_BODY_BYTES))
}

pub(crate) fn parse_body<T: serde::de::DeserializeOwned>(body: &[u8]) -> xboct_log_core::Result<T> {
    let body = if body.is_empty() {
        b"{}".as_slice()
    } else {
        body
    };
    serde_json::from_slice(body).map_err(|source| OpsError::RequestBodyNotJson { source }.into())
}

pub(crate) fn request_ctx(state: &AppState, headers: &HeaderMap, access: Access) -> Ctx {
    let client = headers
        .get(CLIENT_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(client_label);
    let meta = crate::auth::request_meta(
        ActivitySource::Ui,
        client,
        access.actor().cloned(),
        &state.instance_id,
    );
    Ctx::new(
        state.db.clone(),
        state.events.clone(),
        state.config.clone(),
        access,
        meta,
    )
}

async fn op_endpoint(
    state: &AppState,
    headers: &HeaderMap,
    access: Access,
    body: &[u8],
    name: &str,
) -> Response {
    let input = match parse_body(body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    let ctx = request_ctx(state, headers, access);
    match dispatch(&ctx, name, input).await {
        Ok(value) => ok_response(value),
        Err(error) => error_response(&error),
    }
}

pub(crate) fn ok_response(value: serde_json::Value) -> Response {
    Json(value).into_response()
}

pub(crate) async fn no_store_response(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
    response
}

pub(crate) fn error_response(error: &AppError) -> Response {
    let status =
        StatusCode::from_u16(error.status().as_u16()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let body = ErrorBody {
        kind: error.kind(),
        message: error.message(),
        reason: error.reason(),
    };
    (status, Json(body)).into_response()
}

async fn load_auth_context(
    State(auth): State<Arc<AuthService>>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let mode = match auth.mode().await {
        Ok(mode) => mode,
        Err(error) => return error_response(&error),
    };
    let credential = if mode == AuthMode::Required {
        match parse_credential(request.headers()) {
            Some(credential) => match auth.resolve_credential(&credential).await {
                Ok(credential) => credential,
                Err(error) => return error_response(&error),
            },
            None => None,
        }
    } else {
        None
    };
    let context = match mode {
        AuthMode::Local => AuthContext::Local,
        AuthMode::Required => AuthContext::Required { credential },
    };
    request.extensions_mut().insert(context);
    next.run(request).await
}

async fn require_api_session(
    State(auth): State<Arc<AuthService>>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let mode = match auth.mode().await {
        Ok(mode) => mode,
        Err(error) => return error_response(&error),
    };
    let context = match mode {
        AuthMode::Local => AuthContext::Local,
        AuthMode::Required => {
            let Some(credential) = parse_credential(request.headers()) else {
                return error_response(&AuthError::SignInRequired.into());
            };
            match auth.resolve_credential(&credential).await {
                Ok(Some(credential)) => AuthContext::Required {
                    credential: Some(credential),
                },
                Ok(None) => return error_response(&AuthError::SignInRequired.into()),
                Err(error) => return error_response(&error),
            }
        }
    };
    request.extensions_mut().insert(context);
    next.run(request).await
}

async fn require_mcp_session(
    State((auth, oauth)): State<(Arc<AuthService>, Arc<OAuthRuntime>)>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let mode = match auth.mode().await {
        Ok(mode) => mode,
        Err(error) => return error_response(&error),
    };
    let access = match mode {
        AuthMode::Local => Access::local(),
        AuthMode::Required => {
            let Some(credential) = parse_credential(request.headers()) else {
                return mcp_unauthorized(&oauth.origin, false);
            };
            if credential.is_cookie()
                && let Some(origin) = request.headers().get(header::ORIGIN)
                && !origin
                    .to_str()
                    .is_ok_and(|value| value.eq_ignore_ascii_case(oauth.origin.as_str()))
            {
                return error_response(&AuthError::CrossOriginCookieAccess.into());
            }
            let resource = oauth.origin.resource();
            match auth.resolve_mcp_credential(&credential, &resource).await {
                Ok(Some(credential)) => Access::user(credential.principal().clone()),
                Ok(None) => return mcp_unauthorized(&oauth.origin, true),
                Err(error) => return error_response(&error),
            }
        }
    };
    request.extensions_mut().insert(access);
    next.run(request).await
}

fn mcp_unauthorized(origin: &oauth::PublicOrigin, invalid_token: bool) -> Response {
    let mut response = error_response(&AuthError::SignInRequired.into());
    response.headers_mut().insert(
        header::WWW_AUTHENTICATE,
        oauth::routes::www_authenticate_header(origin, invalid_token),
    );
    response
}

fn client_label(value: &str) -> Option<String> {
    let valid = !value.is_empty()
        && value.len() <= 64
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        });
    valid.then(|| value.to_string())
}

pub(crate) type McpService = StreamableHttpService<mcp::Backlog, LocalSessionManager>;

fn mcp_service(state: &AppState) -> McpService {
    let backlog = mcp::Backlog::new(
        state.db.clone(),
        state.config.clone(),
        state.events.clone(),
        state.instance_id.clone(),
    );
    let mut config = StreamableHttpServerConfig::default();
    config.allowed_hosts = state.oauth.origin.allowed_hosts();
    config.max_request_body_bytes = MAX_REQUEST_BODY_BYTES;
    config.session_store = Some(state.sessions.clone());
    let mut manager = LocalSessionManager::default();
    manager.session_config.keep_alive = Some(Duration::from_secs(60 * 60));
    StreamableHttpService::new(move || Ok(backlog.clone()), Arc::new(manager), config)
}

#[cfg(test)]
mod tests;
