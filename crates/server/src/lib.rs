#![forbid(unsafe_code)]

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::{
    Extension, Json, Router,
    body::{Body, Bytes, to_bytes},
    extract::{ConnectInfo, Path, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event, Sse},
    },
    routing::{any, get, post},
};
use chrono::Local;
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService,
    session::{SessionStore, local::LocalSessionManager},
};
use tokio::sync::broadcast::error::RecvError;
use tower::ServiceExt;
use xboct_log_core::{
    APP_NAME, ActivitySource, AppError, AttachmentId, BackupKind, CLIENT_HEADER, Config, Db,
    Events, attachment_format, media::AttachmentKind as Kind, read_attachment_file,
    read_deleted_attachment_file, run_backup,
};
use xboct_log_ops::{Ctx, dispatch, metadata, system::Health};

use crate::auth::{
    Auth, AuthMode, AuthOutcome, AuthStore, COOKIE_NAME, LoginAttempt, Principal, TOKEN_HEADER,
};
use crate::contract::{
    AuthState, ErrorBody, LoginInput, LoginOutput, LogoutOutput, Session, SessionSlot,
};

pub mod auth;
mod contract;
pub mod mcp;
mod mcp_sessions;
mod mcp_text;
pub use mcp_sessions::SqliteSessionStore;
pub mod openapi;
pub mod static_files;

const HEARTBEAT: Duration = Duration::from_secs(15);

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Db>,
    pub config: Arc<Config>,
    pub events: Arc<Events>,
    pub sessions: Arc<dyn SessionStore>,
    pub auth: Arc<AuthStore>,
    pub instance_id: String,
}

pub fn app(state: AppState, hook_enabled: bool) -> Router {
    let service = mcp_service(&state);
    let web_dir = state.config.web_dir.clone();
    Router::new()
        .merge(ops_router())
        .route(
            "/api/hook",
            post(
                move |State(state): State<AppState>,
                      Extension(auth): Extension<Auth>,
                      headers: HeaderMap,
                      body: Bytes| async move {
                    hook_endpoint(&state, &headers, &auth, &body, hook_enabled).await
                },
            ),
        )
        .route("/api/auth/state", get(auth_state))
        .route("/api/auth/login", post(login))
        .route("/api/auth/logout", post(logout))
        .route("/api/health", get(health))
        .route("/api/openapi.json", get(openapi_document))
        .route("/api/events", get(events))
        .route("/api/backup", post(backup))
        .route("/media/{id}", get(media))
        .route("/deleted/media/{id}", get(deleted_media))
        .route("/mcp", any(mcp_entry))
        .layer(Extension(service))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .with_state(state)
        .fallback(move |method: Method, uri: axum::http::Uri| {
            let web_dir = web_dir.clone();
            async move { static_files::serve(&web_dir, method, uri).await }
        })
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
                      Extension(auth): Extension<Auth>,
                      headers: HeaderMap,
                      body: Bytes| async move {
                    op_endpoint(&state, &headers, &auth, &body, name).await
                },
            ),
        );
    }
    router
}

fn parse_body<T: serde::de::DeserializeOwned>(body: &[u8]) -> xboct_log_core::Result<T> {
    let body = if body.is_empty() {
        b"{}".as_slice()
    } else {
        body
    };
    serde_json::from_slice(body)
        .map_err(|error| AppError::validation(format!("the request body is not json: {error}")))
}

fn request_ctx(state: &AppState, headers: &HeaderMap, auth: &Auth) -> Ctx {
    let client = headers
        .get(CLIENT_HEADER)
        .and_then(|value| value.to_str().ok())
        .and_then(client_label);
    let meta =
        crate::auth::request_meta(ActivitySource::Ui, client, Some(auth), &state.instance_id);
    Ctx::new(
        state.db.clone(),
        state.events.clone(),
        state.config.clone(),
        meta,
    )
}

async fn op_endpoint(
    state: &AppState,
    headers: &HeaderMap,
    auth: &Auth,
    body: &[u8],
    name: &str,
) -> Response {
    let input = match parse_body(body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    let ctx = request_ctx(state, headers, auth);
    match dispatch(&ctx, name, input).await {
        Ok(value) => ok_response(value),
        Err(error) => error_response(&error),
    }
}

async fn hook_endpoint(
    state: &AppState,
    headers: &HeaderMap,
    auth: &Auth,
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
    let ctx = request_ctx(state, headers, auth);
    match dispatch(&ctx, "hook", input).await {
        Ok(value) => ok_response(value),
        Err(error) => error_response(&error),
    }
}

fn ok_response(value: serde_json::Value) -> Response {
    Json(value).into_response()
}

fn error_response(error: &AppError) -> Response {
    let status =
        StatusCode::from_u16(error.status().as_u16()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let body = ErrorBody {
        kind: error.kind(),
        message: error.message().to_owned(),
        reason: error.reason(),
    };
    (status, Json(body)).into_response()
}

async fn auth_middleware(
    State(state): State<AppState>,
    mut request: Request<Body>,
    next: Next,
) -> Response {
    let mode = match state.auth.mode().await {
        Ok(mode) => mode,
        Err(error) => return error_response(&error),
    };
    let principal = if mode == AuthMode::Required {
        match request_token(request.headers()) {
            Some(token) => match state.auth.resolve_token(&token).await {
                Ok(Some(actor)) => Some(Principal { actor }),
                Ok(None) => None,
                Err(error) => return error_response(&error),
            },
            None => None,
        }
    } else {
        None
    };
    if mode == AuthMode::Required && principal.is_none() && !is_public_path(request.uri().path()) {
        return error_response(&AppError::unauthorized("sign in required"));
    }
    request.extensions_mut().insert(Auth { mode, principal });
    next.run(request).await
}

fn is_public_path(path: &str) -> bool {
    matches!(
        path,
        "/api/health" | "/api/auth/state" | "/api/auth/login" | "/api/auth/logout" | "/api/hook"
    ) || !(path.starts_with("/api/")
        || path.starts_with("/mcp")
        || path.starts_with("/media/")
        || path.starts_with("/deleted/media/"))
}

fn request_token(headers: &HeaderMap) -> Option<String> {
    if let Some(value) = headers
        .get(TOKEN_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Some(value.to_owned());
    }
    if let Some(value) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Some(value.to_owned());
    }
    headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|cookie| {
                let (name, value) = cookie.trim().split_once('=')?;
                (name == COOKIE_NAME && !value.is_empty()).then(|| value.to_owned())
            })
        })
}

async fn auth_state(Extension(auth): Extension<Auth>) -> Response {
    let state = match auth.mode {
        AuthMode::Local => AuthState::Local,
        AuthMode::Required => AuthState::Required {
            session: match auth.principal {
                Some(value) => SessionSlot::SignedIn(Session {
                    username: value.actor.name,
                }),
                None => SessionSlot::SignedOut,
            },
        },
    };
    Json(state).into_response()
}

async fn login(
    State(state): State<AppState>,
    Extension(auth): Extension<Auth>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if auth.mode == AuthMode::Local {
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
    if let Some(previous) = request_token(&headers)
        && let Err(error) = state.auth.revoke_token(&previous).await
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
    if let Some(token) = request_token(&headers)
        && let Err(error) = state.auth.revoke_token(&token).await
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

fn is_loopback_host(headers: &HeaderMap) -> bool {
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
fn login_source(peer: &SocketAddr, headers: &HeaderMap) -> IpAddr {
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

fn client_label(value: &str) -> Option<String> {
    let valid = !value.is_empty()
        && value.len() <= 64
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        });
    valid.then(|| value.to_string())
}

type McpService = StreamableHttpService<mcp::Backlog, LocalSessionManager>;

fn mcp_service(state: &AppState) -> McpService {
    let backlog = mcp::Backlog::new(
        state.db.clone(),
        state.config.clone(),
        state.events.clone(),
        state.instance_id.clone(),
    );
    let mut config = StreamableHttpServerConfig::default();
    config.session_store = Some(state.sessions.clone());
    let mut manager = LocalSessionManager::default();
    manager.session_config.keep_alive = Some(Duration::from_secs(60 * 60));
    StreamableHttpService::new(move || Ok(backlog.clone()), Arc::new(manager), config)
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

const SESSION_EXPIRED_BODY: &str =
    "Not Found: Session expired. Reconnect is automatic. Repeat the request.";
const MAX_ERROR_BODY: usize = 64 * 1024;
const SESSION_ERROR_CONTEXTS: [&str; 4] = [
    "check session",
    "restore session",
    "get session",
    "accept message",
];

async fn normalize_mcp_response(response: Response) -> Response {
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

async fn openapi_document() -> Json<serde_json::Value> {
    Json(openapi::document())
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

async fn events(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let events = state.events.clone();
    let auth = state.auth.clone();
    let token = request_token(&headers);
    let mut changes = events.subscribe();
    let mut resets = events.subscribe_reset();
    let stream = async_stream::stream! {
        let seq = events.current_seq();
        yield Ok::<Event, std::convert::Infallible>(sse_event("sync", &serde_json::json!({ "seq": seq })));
        let mut heartbeat = tokio::time::interval(HEARTBEAT);
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = heartbeat.tick() => {
                    let mode = match auth.mode().await {
                        Ok(mode) => mode,
                        Err(_) => break,
                    };
                    if mode == AuthMode::Required {
                        let valid = match &token {
                            Some(value) => auth
                                .resolve_token(value)
                                .await
                                .is_ok_and(|actor| actor.is_some()),
                            None => false,
                        };
                        if !valid {
                            break;
                        }
                    }
                    yield Ok::<Event, std::convert::Infallible>(Event::default().comment("ping"));
                }
                change = changes.recv() => match change {
                    Ok(change) => yield Ok(sse_event("change", &change)),
                    Err(RecvError::Lagged(_)) => {
                        yield Ok(sse_event("sync", &serde_json::json!({ "seq": events.current_seq() })));
                    }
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

async fn backup(State(state): State<AppState>) -> Response {
    let saved = run_backup(
        &state.db,
        &state.config.backup_dir,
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

async fn media(State(state): State<AppState>, Path(id): Path<AttachmentId>) -> Response {
    let contents = read_attachment_file(&state.db, &state.config.resolved_media_dir(), &id).await;
    media_response(contents)
}

async fn deleted_media(State(state): State<AppState>, Path(id): Path<AttachmentId>) -> Response {
    let contents =
        read_deleted_attachment_file(&state.db, &state.config.resolved_media_dir(), &id).await;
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
#[cfg(test)]
mod tests;
