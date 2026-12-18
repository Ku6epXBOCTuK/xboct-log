use std::net::{IpAddr, SocketAddr};

use axum::{
    Extension, Json, Router,
    body::{Body, Bytes, to_bytes},
    extract::{ConnectInfo, Path, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header},
    response::{
        IntoResponse, Response,
        sse::{Event, Sse},
    },
    routing::{any, get, post},
};
use chrono::Local;
use schemars::JsonSchema;
use serde_json::Value;
use tokio::sync::broadcast::error::RecvError;
use tower::ServiceExt;
use xboct_log_core::{
    APP_NAME, Access, AppError, AttachmentId, BackupKind, attachment_format,
    media::AttachmentKind as Kind, read_attachment_file, read_deleted_attachment_file, run_backup,
};
use xboct_log_ops::{operation_schema, schema_of};

use crate::auth::{
    AuthContext, AuthMode, AuthOutcome, COOKIE_NAME, LoginAttempt, parse_credential,
};
use crate::contract::{
    AuthState, Health, LoginInput, LoginOutput, LogoutOutput, OAuthConsent,
    OAuthConsentDecisionInput, OAuthConsentInput, OAuthConsentResult, OAuthGrantRevokeInput,
    OAuthGrants, OAuthRevokeGrantResult, Session, SessionSlot,
};
use crate::{AppState, McpService, error_response, ok_response, parse_body, request_ctx};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RouteAccess {
    Public,
    Session,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RouteMethod {
    Get,
    Post,
    Any,
}

impl RouteMethod {
    pub(crate) fn openapi(self) -> Option<&'static str> {
        match self {
            Self::Get => Some("get"),
            Self::Post => Some("post"),
            Self::Any => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RetryKind {
    Query,
    Command,
}

impl RetryKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Query => "query",
            Self::Command => "command",
        }
    }
}

pub(crate) struct JsonRoute {
    pub(crate) operation_id: &'static str,
    pub(crate) summary: &'static str,
    pub(crate) kind: RetryKind,
    pub(crate) request: Option<fn() -> Value>,
    pub(crate) response: fn() -> Value,
    pub(crate) errors: &'static [(u16, &'static str)],
}

pub(crate) enum Transport {
    Json(JsonRoute),
    Stream,
    Binary,
    Document,
    Protocol,
    Snapshot,
}

pub(crate) struct Route {
    pub(crate) method: RouteMethod,
    pub(crate) path: &'static str,
    pub(crate) access: RouteAccess,
    pub(crate) transport: Transport,
}

fn schema<T: JsonSchema>() -> Value {
    schema_of::<T>()
}

fn hook_input() -> Value {
    operation_schema("hook").expect("hook operation").input
}

fn hook_output() -> Value {
    operation_schema("hook").expect("hook operation").output
}

pub(crate) const ROUTES: &[Route] = &[
    Route {
        method: RouteMethod::Get,
        path: "/api/health",
        access: RouteAccess::Public,
        transport: Transport::Json(JsonRoute {
            operation_id: "health",
            summary: "Report the app name, version and instance id",
            kind: RetryKind::Query,
            request: None,
            response: schema::<Health>,
            errors: &[],
        }),
    },
    Route {
        method: RouteMethod::Get,
        path: "/api/auth/state",
        access: RouteAccess::Public,
        transport: Transport::Json(JsonRoute {
            operation_id: "auth_state",
            summary: "Report whether authentication is required and if the caller is signed in",
            kind: RetryKind::Query,
            request: None,
            response: schema::<AuthState>,
            errors: &[],
        }),
    },
    Route {
        method: RouteMethod::Post,
        path: "/api/auth/login",
        access: RouteAccess::Public,
        transport: Transport::Json(JsonRoute {
            operation_id: "auth_login",
            summary: "Exchange a username and password for a session",
            kind: RetryKind::Command,
            request: Some(schema::<LoginInput>),
            response: schema::<LoginOutput>,
            errors: &[
                (401, "The credentials are not valid"),
                (404, "Authentication is disabled"),
                (429, "Too many sign-in attempts"),
            ],
        }),
    },
    Route {
        method: RouteMethod::Post,
        path: "/api/auth/logout",
        access: RouteAccess::Public,
        transport: Transport::Json(JsonRoute {
            operation_id: "auth_logout",
            summary: "Revoke the current session and clear the cookie",
            kind: RetryKind::Command,
            request: None,
            response: schema::<LogoutOutput>,
            errors: &[],
        }),
    },
    Route {
        method: RouteMethod::Post,
        path: "/api/hook",
        access: RouteAccess::Public,
        transport: Transport::Json(JsonRoute {
            operation_id: "hook",
            summary: "Close tasks found by repository from a hook payload",
            kind: RetryKind::Command,
            request: Some(hook_input),
            response: hook_output,
            errors: &[
                (400, "The input is not valid"),
                (401, "Sign in is required"),
                (403, "The caller lacks permission"),
                (404, "The thing does not exist"),
                (409, "The change clashes with the current state"),
                (500, "The operation failed"),
            ],
        }),
    },
    Route {
        method: RouteMethod::Get,
        path: "/api/openapi.json",
        access: RouteAccess::Session,
        transport: Transport::Document,
    },
    Route {
        method: RouteMethod::Get,
        path: "/api/events",
        access: RouteAccess::Session,
        transport: Transport::Stream,
    },
    Route {
        method: RouteMethod::Post,
        path: "/api/backup",
        access: RouteAccess::Session,
        transport: Transport::Snapshot,
    },
    Route {
        method: RouteMethod::Get,
        path: "/media/{id}",
        access: RouteAccess::Session,
        transport: Transport::Binary,
    },
    Route {
        method: RouteMethod::Get,
        path: "/deleted/media/{id}",
        access: RouteAccess::Session,
        transport: Transport::Binary,
    },
    Route {
        method: RouteMethod::Post,
        path: "/api/auth/oauth_consent",
        access: RouteAccess::Session,
        transport: Transport::Json(JsonRoute {
            operation_id: "oauth_consent",
            summary: "Describe a pending OAuth consent request",
            kind: RetryKind::Query,
            request: Some(schema::<OAuthConsentInput>),
            response: schema::<OAuthConsent>,
            errors: &[
                (401, "Sign in is required"),
                (403, "The request origin is not allowed"),
                (404, "The consent request expired or was not found"),
            ],
        }),
    },
    Route {
        method: RouteMethod::Post,
        path: "/api/auth/oauth_decision",
        access: RouteAccess::Session,
        transport: Transport::Json(JsonRoute {
            operation_id: "oauth_decision",
            summary: "Approve or deny a pending OAuth consent request",
            kind: RetryKind::Command,
            request: Some(schema::<OAuthConsentDecisionInput>),
            response: schema::<OAuthConsentResult>,
            errors: &[
                (401, "Sign in is required"),
                (403, "The request origin is not allowed"),
                (404, "The consent request was not found"),
                (409, "The consent request expired or was already handled"),
            ],
        }),
    },
    Route {
        method: RouteMethod::Post,
        path: "/api/auth/oauth_grants",
        access: RouteAccess::Session,
        transport: Transport::Json(JsonRoute {
            operation_id: "oauth_grants",
            summary: "List MCP clients connected to the signed-in account",
            kind: RetryKind::Query,
            request: None,
            response: schema::<OAuthGrants>,
            errors: &[(401, "Sign in is required"), (500, "The operation failed")],
        }),
    },
    Route {
        method: RouteMethod::Post,
        path: "/api/auth/oauth_grants_revoke",
        access: RouteAccess::Session,
        transport: Transport::Json(JsonRoute {
            operation_id: "oauth_grants_revoke",
            summary: "Disconnect an MCP client from the signed-in account",
            kind: RetryKind::Command,
            request: Some(schema::<OAuthGrantRevokeInput>),
            response: schema::<OAuthRevokeGrantResult>,
            errors: &[
                (401, "Sign in is required"),
                (403, "The request origin is not allowed"),
                (500, "The operation failed"),
            ],
        }),
    },
    Route {
        method: RouteMethod::Any,
        path: "/mcp",
        access: RouteAccess::Session,
        transport: Transport::Protocol,
    },
];

pub(crate) fn stateless_router() -> Router<AppState> {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/auth/logout", post(logout))
}

pub(crate) fn auth_context_router(hook_enabled: bool) -> Router<AppState> {
    Router::new()
        .route(
            "/api/hook",
            post(
                move |State(state): State<AppState>,
                      Extension(auth): Extension<AuthContext>,
                      headers: HeaderMap,
                      body: Bytes| async move {
                    hook_endpoint(&state, &headers, &auth, &body, hook_enabled).await
                },
            ),
        )
        .route("/api/auth/state", get(auth_state))
        .route("/api/auth/login", post(login))
}

pub(crate) fn protected_router() -> Router<AppState> {
    Router::new()
        .route("/api/openapi.json", get(openapi_document))
        .route("/api/events", get(events))
        .route("/api/backup", post(backup))
        .route("/media/{id}", get(media))
        .route("/deleted/media/{id}", get(deleted_media))
        .route(
            "/api/auth/oauth_consent",
            post(crate::oauth::routes::consent),
        )
        .route(
            "/api/auth/oauth_decision",
            post(crate::oauth::routes::decision),
        )
        .route("/api/auth/oauth_grants", post(crate::oauth::routes::grants))
        .route(
            "/api/auth/oauth_grants_revoke",
            post(crate::oauth::routes::revoke_grants),
        )
}

pub(crate) fn mcp_router() -> Router<AppState> {
    Router::new().route("/mcp", any(mcp_entry))
}

async fn hook_endpoint(
    state: &AppState,
    headers: &HeaderMap,
    auth: &AuthContext,
    body: &[u8],
    hook_enabled: bool,
) -> Response {
    if !hook_enabled {
        return error_response(&AppError::not_found(
            "the hook endpoint is disabled on a non-loopback address",
        ));
    }
    let input = match parse_body(body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    let access = match auth.access() {
        Ok(access) => access,
        Err(error) => return error_response(&error),
    };
    let ctx = request_ctx(state, headers, access);
    match xboct_log_ops::dispatch(&ctx, "hook", input).await {
        Ok(value) => ok_response(value),
        Err(error) => error_response(&error),
    }
}

async fn auth_state(Extension(auth): Extension<AuthContext>) -> Response {
    let state = match auth.mode() {
        AuthMode::Local => AuthState::Local,
        AuthMode::Required => AuthState::Required {
            session: match auth.principal() {
                Some(value) => SessionSlot::SignedIn(Session {
                    username: value.actor().name.clone(),
                    role: value.instance_role(),
                }),
                None => SessionSlot::SignedOut,
            },
        },
    };
    Json(state).into_response()
}

async fn login(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if auth.mode() == AuthMode::Local {
        return error_response(&AppError::not_found("authentication is disabled"));
    }
    let input: LoginInput = match parse_body(&body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    let attempt = LoginAttempt {
        source: login_source(&peer, &headers),
        username: input.username,
        password: input.password,
    };
    let actor = match state.auth.authenticate(attempt).await {
        Ok(AuthOutcome::Authenticated(actor)) => actor,
        Ok(AuthOutcome::Rejected) => {
            return error_response(&AppError::unauthorized("invalid username or password"));
        }
        Ok(AuthOutcome::Throttled { retry_after_secs }) => {
            return throttled_response(retry_after_secs);
        }
        Err(error) => return error_response(&error),
    };
    if let Some(previous) = parse_credential(&headers)
        && let Err(error) = state.auth.revoke_session(previous.raw_token()).await
    {
        return error_response(&error);
    }
    let token = match state.auth.create_session(&actor).await {
        Ok(token) => token,
        Err(error) => return error_response(&error),
    };
    let secure = !is_loopback_host(&headers);
    let cookie = session_cookie(Some(&token), state.config.session_ttl_secs, secure).ok();
    let mut response = Json(LoginOutput {
        ok: true,
        username: actor.name,
        token,
    })
    .into_response();
    if let Some(value) = cookie {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(credential) = parse_credential(&headers)
        && let Err(error) = state.auth.revoke_session(credential.raw_token()).await
    {
        return error_response(&error);
    }
    let mut response = Json(LogoutOutput { ok: true }).into_response();
    let secure = !is_loopback_host(&headers);
    if let Ok(value) = session_cookie(None, 0, secure) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

fn session_cookie(
    token: Option<&str>,
    ttl_secs: i64,
    secure: bool,
) -> xboct_log_core::Result<HeaderValue> {
    let mut cookie = format!(
        "{COOKIE_NAME}={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}",
        token.unwrap_or_default(),
        if token.is_some() { ttl_secs } else { 0 }
    );
    if secure {
        cookie.push_str("; Secure");
    }
    HeaderValue::from_str(&cookie)
        .map_err(|error| AppError::unexpected(format!("invalid session cookie: {error}")))
}

pub(crate) fn is_loopback_host(headers: &HeaderMap) -> bool {
    let Some(value) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
    else {
        return true;
    };
    let authority = value.rsplit('@').next().unwrap_or(value);
    let host = if let Some(inside) = authority.strip_prefix('[') {
        inside.split_once(']').map_or(authority, |(host, _)| host)
    } else {
        authority.split(':').next().unwrap_or(authority)
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1") || host.starts_with("127.")
}

// NOTE: only a loopback peer is a trusted proxy; direct clients cannot set the source.
pub(crate) fn login_source(peer: &SocketAddr, headers: &HeaderMap) -> IpAddr {
    if peer.ip().is_loopback() {
        headers
            .get("x-forwarded-for")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| {
                value
                    .rsplit(',')
                    .find_map(|part| part.trim().parse::<IpAddr>().ok())
            })
            .unwrap_or_else(|| peer.ip())
    } else {
        peer.ip()
    }
}

fn throttled_response(retry_after_secs: i64) -> Response {
    let mut response = error_response(&AppError::rate_limited("too many sign-in attempts"));
    if let Ok(value) = HeaderValue::from_str(&retry_after_secs.to_string()) {
        response.headers_mut().insert(header::RETRY_AFTER, value);
    }
    response
}

async fn health(State(state): State<AppState>) -> Response {
    (
        [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        Json(Health {
            ok: true,
            app: APP_NAME,
            version: env!("CARGO_PKG_VERSION"),
            instance_id: state.instance_id.clone(),
        }),
    )
        .into_response()
}

async fn openapi_document() -> Json<serde_json::Value> {
    Json(crate::openapi::document())
}

async fn events(
    State(state): State<AppState>,
    Extension(access): Extension<Access>,
    headers: HeaderMap,
) -> Response {
    let events = state.events.clone();
    let store = state.auth.clone();
    let credential = parse_credential(&headers);
    let restricted = !access.is_admin();
    let mut changes = events.subscribe();
    let mut resets = events.subscribe_reset();
    let stream = async_stream::stream! {
        let seq = events.current_seq();
        yield Ok::<Event, std::convert::Infallible>(sse_event("sync", &serde_json::json!({ "seq": seq })));
        let mut heartbeat = tokio::time::interval(crate::HEARTBEAT);
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = heartbeat.tick() => {
                    let mode = match store.mode().await {
                        Ok(mode) => mode,
                        Err(_) => break,
                    };
                    if mode == AuthMode::Required {
                        let valid = match &credential {
                            Some(value) => store
                                .resolve_credential(value)
                                .await
                                .is_ok_and(|principal| principal.is_some()),
                            None => false,
                        };
                        if !valid {
                            break;
                        }
                    }
                    yield Ok::<Event, std::convert::Infallible>(Event::default().comment("ping"));
                }
                change = changes.recv() => match change {
                    Ok(change) => {
                        if restricted {
                            let minimal = serde_json::json!({
                                "seq": change.seq,
                                "entity": change.entity,
                            });
                            yield Ok(sse_event("change", &minimal));
                        } else {
                            yield Ok(sse_event("change", &change));
                        }
                    }
                    Err(RecvError::Lagged(_)) => yield Ok(sse_event("sync", &serde_json::json!({ "seq": events.current_seq() }))),
                    Err(RecvError::Closed) => break,
                },
                result = resets.changed() => {
                    if result.is_err() {
                        break;
                    }
                    yield Ok(sse_event("reset", &serde_json::json!({})));
                }
            }
        }
    };

    let mut response = Sse::new(stream).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache, no-transform"),
    );
    headers.insert(header::CONNECTION, HeaderValue::from_static("keep-alive"));
    headers.insert(
        HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    response
}

fn sse_event<T: serde::Serialize>(name: &str, data: &T) -> Event {
    let payload = serde_json::to_string(data).unwrap_or_else(|_| "null".to_owned());
    Event::default().event(name).data(payload)
}

#[derive(serde::Serialize)]
struct BackupSaved {
    ok: bool,
    path: String,
}

#[derive(serde::Serialize)]
struct BackupFailed {
    ok: bool,
    error: String,
}

async fn backup(State(state): State<AppState>, Extension(access): Extension<Access>) -> Response {
    if let Err(error) = access.require_admin() {
        return error_response(&error);
    }
    let backup_dir = state.config.data.backups();
    let saved = run_backup(
        &state.db,
        &backup_dir,
        &state.config.backup,
        BackupKind::Manual,
        Local::now(),
    )
    .await;

    match saved {
        Ok(path) => (
            StatusCode::OK,
            Json(BackupSaved {
                ok: true,
                path: path.to_string_lossy().into_owned(),
            }),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(BackupFailed {
                ok: false,
                error: error.message().to_owned(),
            }),
        )
            .into_response(),
    }
}

async fn media(
    State(state): State<AppState>,
    Extension(access): Extension<Access>,
    Path(id): Path<AttachmentId>,
) -> Response {
    let scope = access.read_scope();
    let media_dir = state.config.data.media();
    let contents = read_attachment_file(&state.db, &media_dir, &id, &scope).await;
    media_response(contents)
}

async fn deleted_media(
    State(state): State<AppState>,
    Extension(access): Extension<Access>,
    Path(id): Path<AttachmentId>,
) -> Response {
    let scope = access.read_scope();
    let media_dir = state.config.data.media();
    let contents = read_deleted_attachment_file(&state.db, &media_dir, &id, &scope).await;
    media_response(contents)
}

fn media_response(
    contents: xboct_log_core::Result<xboct_log_core::AttachmentContents>,
) -> Response {
    match contents {
        Ok(contents) => {
            let length = contents.data.len();
            let mut response = Response::new(Body::from(contents.data));
            let headers = response.headers_mut();
            for (name, value) in media_headers(&contents.file_name) {
                headers.insert(name, value);
            }
            if let Ok(value) = HeaderValue::from_str(&length.to_string()) {
                headers.insert(header::CONTENT_LENGTH, value);
            }
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            response
        }
        Err(error) => media_error(&error),
    }
}

fn media_error(error: &AppError) -> Response {
    let status =
        StatusCode::from_u16(error.status().as_u16()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let mut response = Response::new(Body::from(error.message().to_owned()));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    response
}

fn media_headers(file_name: &str) -> Vec<(HeaderName, HeaderValue)> {
    let format = attachment_format(file_name);
    let mime = format.map_or("application/octet-stream", |format| format.mime);
    let inline = format.is_some_and(|format| format.kind != Kind::File);
    let sanitized: String = file_name
        .chars()
        .map(|character| match character {
            '"' | '\\' | '\r' | '\n' => '_',
            other => other,
        })
        .collect();
    let disposition = format!(
        "{}; filename=\"{sanitized}\"",
        if inline { "inline" } else { "attachment" }
    );

    let mut headers = vec![
        (
            header::CONTENT_TYPE,
            HeaderValue::from_str(mime)
                .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
        ),
        (
            header::CONTENT_DISPOSITION,
            HeaderValue::from_bytes(disposition.as_bytes())
                .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
        ),
        (
            HeaderName::from_static("x-content-type-options"),
            HeaderValue::from_static("nosniff"),
        ),
    ];

    // NOTE: Chromium's PDF viewer is blocked by the sandbox directive (crbug 41131921)
    if let Some(format) = format
        && inline
        && format.kind != Kind::Pdf
    {
        headers.push((
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; sandbox"),
        ));
    }
    headers
}

async fn mcp_entry(Extension(service): Extension<McpService>, request: Request<Body>) -> Response {
    if request.method() == Method::GET {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::CONTENT_TYPE, "application/json")],
            METHOD_NOT_ALLOWED_BODY,
        )
            .into_response();
    }
    let response = match service.oneshot(request).await {
        Ok(response) => response.into_response(),
        Err(never) => match never {},
    };
    normalize_mcp_response(response).await
}

const METHOD_NOT_ALLOWED_BODY: &str =
    r#"{"jsonrpc":"2.0","error":{"code":-32000,"message":"Method not allowed."},"id":null}"#;
pub(crate) const SESSION_EXPIRED_BODY: &str =
    "Not Found: Session expired. Reconnect is automatic. Repeat the request.";
const MAX_ERROR_BODY: usize = 64 * 1024;
const SESSION_ERROR_CONTEXTS: [&str; 4] = [
    "check session",
    "restore session",
    "get session",
    "accept message",
];

pub(crate) async fn normalize_mcp_response(response: Response) -> Response {
    if response.status() != StatusCode::INTERNAL_SERVER_ERROR {
        return response;
    }
    let (parts, body) = response.into_parts();
    let bytes = match to_bytes(body, MAX_ERROR_BODY).await {
        Ok(bytes) => bytes,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    if session_error(&bytes) {
        return (StatusCode::NOT_FOUND, SESSION_EXPIRED_BODY).into_response();
    }
    Response::from_parts(parts, Body::from(bytes))
}

fn session_error(body: &[u8]) -> bool {
    let text = String::from_utf8_lossy(body);
    let Some(text) = text.strip_prefix("Encounter an error when ") else {
        return false;
    };
    SESSION_ERROR_CONTEXTS
        .iter()
        .any(|context| text.starts_with(context))
}
