use axum::{
    Extension, Json, Router,
    body::{Body, Bytes, to_bytes},
    extract::{Path, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header},
    middleware,
    response::{
        IntoResponse, Response,
        sse::{Event, Sse},
    },
    routing::{any, delete, get, post, put},
};
use chrono::Local;
use schemars::JsonSchema;
use serde_json::Value;
use tokio::sync::broadcast::error::RecvError;
use tower::ServiceExt;
use xboct_log_core::{
    APP_NAME, Access, AppError, AttachmentId, BackupKind, RepoKey, attachment_format,
    media::AttachmentKind as Kind, read_attachment_file, read_deleted_attachment_file,
    resolve_webhook_token, run_backup,
};
use xboct_log_core::{AuthError, SourceOperation, UnexpectedError};
use xboct_log_ops::{operation_schema, schema_of};

use crate::accounts::{AccountDetails, UserAccount};
use crate::auth::{
    AdminApi, AdminSession, AuthContext, AuthMode, AuthOutcome, COOKIE_NAME, LoginAttempt,
    Password, SessionCaller, Username, bearer_token, parse_credential,
};
use crate::contract::{
    AccountDetailsView, AccountList, AccountOperationResult, AccountPasswordResetInput,
    AccountView, AuthState, ChangePasswordInput, CreateAccountInput, Health, LoginInput,
    LoginOutput, LogoutOutput, OAuthConsent, OAuthConsentDecisionInput, OAuthConsentInput,
    OAuthConsentResult, OAuthGrantRevokeInput, OAuthGrants, OAuthRevokeGrantResult,
    ProjectGrantView, RepoKeysInput, RepoKeysOutput, Session, SessionSlot, SessionView,
    UserTokenView,
};
use crate::request::RequestInfo;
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
    Put,
    Delete,
    Any,
}

impl RouteMethod {
    pub(crate) fn openapi(self) -> Option<&'static str> {
        match self {
            Self::Get => Some("get"),
            Self::Post => Some("post"),
            Self::Put => Some("put"),
            Self::Delete => Some("delete"),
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
        method: RouteMethod::Post,
        path: "/api/repo_keys",
        access: RouteAccess::Public,
        transport: Transport::Json(JsonRoute {
            operation_id: "repo_keys",
            summary: "Normalize repository references to canonical host/owner/name keys",
            kind: RetryKind::Query,
            request: Some(schema::<RepoKeysInput>),
            response: schema::<RepoKeysOutput>,
            errors: &[(400, "The input is not valid")],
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
                (403, "Sign in requires https outside loopback"),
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
            summary: "Close tasks in the project selected by the hook token",
            kind: RetryKind::Command,
            request: Some(hook_input),
            response: hook_output,
            errors: &[
                (400, "The input is not valid"),
                (401, "A valid hook token is required"),
                (403, "The remote does not match the project repository"),
                (404, "The thing does not exist or the hook is disabled"),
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
        method: RouteMethod::Get,
        path: "/api/accounts",
        access: RouteAccess::Session,
        transport: Transport::Json(JsonRoute {
            operation_id: "account_list",
            summary: "List accounts of the instance",
            kind: RetryKind::Query,
            request: None,
            response: schema::<AccountList>,
            errors: &[
                (401, "Sign in is required"),
                (403, "Administrator access is required"),
                (404, "Authentication is disabled"),
                (500, "The operation failed"),
            ],
        }),
    },
    Route {
        method: RouteMethod::Get,
        path: "/api/accounts/{username}",
        access: RouteAccess::Session,
        transport: Transport::Json(JsonRoute {
            operation_id: "account_get",
            summary: "Describe an account and its credentials",
            kind: RetryKind::Query,
            request: None,
            response: schema::<AccountDetailsView>,
            errors: &[
                (401, "Sign in is required"),
                (403, "Administrator access is required"),
                (
                    404,
                    "The account does not exist or authentication is disabled",
                ),
                (500, "The operation failed"),
            ],
        }),
    },
    Route {
        method: RouteMethod::Post,
        path: "/api/accounts",
        access: RouteAccess::Session,
        transport: Transport::Json(JsonRoute {
            operation_id: "account_create",
            summary: "Create an account",
            kind: RetryKind::Command,
            request: Some(schema::<CreateAccountInput>),
            response: schema::<AccountView>,
            errors: &[
                (400, "The input is not valid"),
                (401, "Sign in is required"),
                (403, "Administrator access is required"),
                (404, "Authentication is disabled"),
                (409, "The account already exists"),
                (500, "The operation failed"),
            ],
        }),
    },
    Route {
        method: RouteMethod::Post,
        path: "/api/accounts/{username}/password-reset",
        access: RouteAccess::Session,
        transport: Transport::Json(JsonRoute {
            operation_id: "account_password_reset",
            summary: "Set a new password and revoke every credential of an account",
            kind: RetryKind::Command,
            request: Some(schema::<AccountPasswordResetInput>),
            response: schema::<AccountOperationResult>,
            errors: &[
                (400, "The input is not valid"),
                (401, "Sign in is required"),
                (403, "Administrator access is required"),
                (
                    404,
                    "The account does not exist or authentication is disabled",
                ),
                (500, "The operation failed"),
            ],
        }),
    },
    Route {
        method: RouteMethod::Delete,
        path: "/api/accounts/{username}/sessions",
        access: RouteAccess::Session,
        transport: Transport::Json(JsonRoute {
            operation_id: "account_revoke_sessions",
            summary: "Revoke every session of an account",
            kind: RetryKind::Command,
            request: None,
            response: schema::<AccountOperationResult>,
            errors: &[
                (401, "Sign in is required"),
                (403, "Administrator access is required"),
                (
                    404,
                    "The account does not exist or authentication is disabled",
                ),
                (500, "The operation failed"),
            ],
        }),
    },
    Route {
        method: RouteMethod::Delete,
        path: "/api/accounts/{username}/tokens-and-oauth-grants",
        access: RouteAccess::Session,
        transport: Transport::Json(JsonRoute {
            operation_id: "account_revoke_tokens_and_oauth",
            summary: "Revoke machine tokens and OAuth grants of an account",
            kind: RetryKind::Command,
            request: None,
            response: schema::<AccountOperationResult>,
            errors: &[
                (401, "Sign in is required"),
                (403, "Administrator access is required"),
                (
                    404,
                    "The account does not exist or authentication is disabled",
                ),
                (500, "The operation failed"),
            ],
        }),
    },
    Route {
        method: RouteMethod::Put,
        path: "/api/auth/password",
        access: RouteAccess::Session,
        transport: Transport::Json(JsonRoute {
            operation_id: "auth_change_password",
            summary: "Change the current password and revoke other credentials",
            kind: RetryKind::Command,
            request: Some(schema::<ChangePasswordInput>),
            response: schema::<AccountOperationResult>,
            errors: &[
                (400, "The input is not valid"),
                (401, "Sign in is required"),
                (
                    403,
                    "An interactive session is required, the origin is not allowed, or the current password is incorrect",
                ),
                (404, "Authentication is disabled"),
                (409, "The password was changed concurrently"),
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
        .route("/api/repo_keys", post(repo_keys))
        .route("/api/auth/logout", post(logout))
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024))
}

pub(crate) fn auth_context_router() -> Router<AppState> {
    Router::new()
        .route("/api/auth/state", get(auth_state))
        .route("/api/auth/login", post(login))
}

pub(crate) fn hook_router(hook_enabled: bool) -> Router<AppState> {
    Router::new().route(
        "/api/hook",
        post(
            move |State(state): State<AppState>, headers: HeaderMap, body: Bytes| async move {
                hook_endpoint(&state, &headers, &body, hook_enabled).await
            },
        ),
    )
}

pub(crate) fn protected_router() -> Router<AppState> {
    Router::new()
        .route("/api/openapi.json", get(openapi_document))
        .route("/api/events", get(events))
        .route("/api/backup", post(backup))
        .route("/media/{id}", get(media))
        .route("/deleted/media/{id}", get(deleted_media))
}

pub(crate) fn sensitive_router() -> Router<AppState> {
    Router::new()
        .route("/api/accounts", get(account_list).post(account_create))
        .route("/api/accounts/{username}", get(account_details))
        .route(
            "/api/accounts/{username}/password-reset",
            post(account_password_reset),
        )
        .route(
            "/api/accounts/{username}/sessions",
            delete(account_revoke_sessions),
        )
        .route(
            "/api/accounts/{username}/tokens-and-oauth-grants",
            delete(account_revoke_tokens_and_oauth),
        )
        .route("/api/auth/password", put(change_own_password))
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
        .layer(middleware::map_response(crate::no_store_response))
}

pub(crate) fn mcp_router() -> Router<AppState> {
    Router::new().route("/mcp", any(mcp_entry))
}

async fn hook_endpoint(
    state: &AppState,
    headers: &HeaderMap,
    body: &[u8],
    hook_enabled: bool,
) -> Response {
    if !hook_enabled {
        return error_response(&AuthError::HookEndpointDisabled.into());
    }
    let Some(token) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(bearer_token)
    else {
        return error_response(&AuthError::HookTokenRequired.into());
    };
    let record = match resolve_webhook_token(&state.db, token).await {
        Ok(Some(record)) => record,
        Ok(None) => return error_response(&AuthError::HookTokenRequired.into()),
        Err(error) => return error_response(&error),
    };
    let input = match parse_body(body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    let access = Access::webhook(record.project_id, record.id);
    let ctx = request_ctx(state, headers, access);
    match xboct_log_ops::dispatch(&ctx, "hook", input).await {
        Ok(value) => ok_response(value),
        Err(error) => error_response(&error),
    }
}

async fn auth_state(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Response {
    let origin = state.oauth.origin.as_str().to_owned();
    let state = match auth.mode() {
        AuthMode::Local => AuthState::Local { origin },
        AuthMode::Required => AuthState::Required {
            origin,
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
    request: RequestInfo,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if auth.mode() == AuthMode::Local {
        return error_response(&AuthError::AuthenticationDisabled.into());
    }
    let Some(secure) = request.session_channel().cookie_secure() else {
        return error_response(&AuthError::SignInRequiresHttps.into());
    };
    let input: LoginInput = match parse_body(&body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    let attempt = LoginAttempt {
        source: request.client_ip(),
        username: input.username,
        password: Password::new(input.password),
    };
    let actor = match state.auth.authenticate(attempt).await {
        Ok(AuthOutcome::Authenticated(actor)) => actor,
        Ok(AuthOutcome::Rejected) => {
            return error_response(&AuthError::InvalidCredentials.into());
        }
        Ok(AuthOutcome::Throttled { retry_after_secs }) => {
            return throttled_response(retry_after_secs);
        }
        Err(error) => return error_response(&error),
    };
    if let Some(previous) = parse_credential(&headers)
        && let Err(error) = state.auth.revoke_credential_session(&previous).await
    {
        return error_response(&error);
    }
    let issued = match state.auth.create_session(&actor).await {
        Ok(issued) => issued,
        Err(error) => return error_response(&error),
    };
    let cookie = session_cookie(Some(&issued.token), state.config.session_ttl_secs, secure).ok();
    let mut response = Json(LoginOutput {
        ok: true,
        username: actor.name,
        token: issued.token,
    })
    .into_response();
    if let Some(value) = cookie {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

async fn logout(
    State(state): State<AppState>,
    request: RequestInfo,
    headers: HeaderMap,
) -> Response {
    if let Some(credential) = parse_credential(&headers)
        && let Err(error) = state.auth.revoke_credential_session(&credential).await
    {
        return error_response(&error);
    }
    let mut response = Json(LogoutOutput { ok: true }).into_response();
    if let Some(secure) = request.session_channel().cookie_secure()
        && let Ok(value) = session_cookie(None, 0, secure)
    {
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
    HeaderValue::from_str(&cookie).map_err(|error| {
        AppError::from(UnexpectedError::Source {
            operation: SourceOperation::BuildSessionCookie,
            source: Box::new(error),
        })
    })
}

fn throttled_response(retry_after_secs: i64) -> Response {
    let mut response = error_response(&AuthError::TooManySignInAttempts.into());
    if let Ok(value) = HeaderValue::from_str(&retry_after_secs.to_string()) {
        response.headers_mut().insert(header::RETRY_AFTER, value);
    }
    response
}

fn account_view(account: UserAccount) -> AccountView {
    AccountView {
        username: account.username,
        role: account.role,
        projects: account
            .projects
            .into_iter()
            .map(|grant| ProjectGrantView {
                project_id: grant.project_id,
                role: grant.role,
            })
            .collect(),
    }
}

fn account_details_view(account: AccountDetails) -> AccountDetailsView {
    AccountDetailsView {
        username: account.username,
        role: account.role,
        projects: account
            .projects
            .into_iter()
            .map(|grant| ProjectGrantView {
                project_id: grant.project_id,
                role: grant.role,
            })
            .collect(),
        sessions: account
            .sessions
            .into_iter()
            .map(|session| SessionView {
                id: session.id,
                created_at: session.created_at,
                expires_at: session.expires_at,
            })
            .collect(),
        tokens: account
            .tokens
            .into_iter()
            .map(|token| UserTokenView {
                id: token.id,
                name: token.name,
                created_at: token.created_at,
            })
            .collect(),
        apps: account
            .apps
            .into_iter()
            .map(|app| crate::contract::OAuthConnectedApp {
                client_id: app.client_id,
                client_name: app.client_name,
                authorizations: app.authorizations,
                connected_at: app.connected_at,
                last_used_at: app.last_used_at,
            })
            .collect(),
    }
}

fn account_ok() -> Response {
    Json(AccountOperationResult { ok: true }).into_response()
}

async fn account_list(State(state): State<AppState>, admin: AdminSession) -> Response {
    match state.accounts.list_accounts(&admin).await {
        Ok(accounts) => Json(AccountList {
            accounts: accounts.into_iter().map(account_view).collect(),
        })
        .into_response(),
        Err(error) => error_response(&error),
    }
}

async fn account_details(
    State(state): State<AppState>,
    admin: AdminSession,
    Path(username): Path<String>,
) -> Response {
    let username = match Username::parse(&username) {
        Ok(username) => username,
        Err(error) => return error_response(&error),
    };
    match state.accounts.account(&admin, &username).await {
        Ok(account) => Json(account_details_view(account)).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn account_create(
    State(state): State<AppState>,
    admin: AdminSession,
    body: Bytes,
) -> Response {
    let input: CreateAccountInput = match parse_body(&body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    let username = match Username::parse(&input.username) {
        Ok(username) => username,
        Err(error) => return error_response(&error),
    };
    match state
        .accounts
        .create_user(&admin, &username, Password::new(input.password), input.role)
        .await
    {
        Ok(_) => match state.accounts.account(&admin, &username).await {
            Ok(account) => Json(AccountView {
                username: account.username,
                role: account.role,
                projects: account
                    .projects
                    .into_iter()
                    .map(|grant| ProjectGrantView {
                        project_id: grant.project_id,
                        role: grant.role,
                    })
                    .collect(),
            })
            .into_response(),
            Err(error) => error_response(&error),
        },
        Err(error) => error_response(&error),
    }
}

async fn account_password_reset(
    State(state): State<AppState>,
    admin: AdminSession,
    Path(username): Path<String>,
    body: Bytes,
) -> Response {
    let username = match Username::parse(&username) {
        Ok(username) => username,
        Err(error) => return error_response(&error),
    };
    let input: AccountPasswordResetInput = match parse_body(&body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    match state
        .accounts
        .reset_password(&admin, &username, Password::new(input.password))
        .await
    {
        Ok(()) => account_ok(),
        Err(error) => error_response(&error),
    }
}

async fn account_revoke_sessions(
    State(state): State<AppState>,
    admin: AdminSession,
    Path(username): Path<String>,
) -> Response {
    let username = match Username::parse(&username) {
        Ok(username) => username,
        Err(error) => return error_response(&error),
    };
    match state.accounts.revoke_sessions(&admin, &username).await {
        Ok(()) => account_ok(),
        Err(error) => error_response(&error),
    }
}

async fn account_revoke_tokens_and_oauth(
    State(state): State<AppState>,
    admin: AdminSession,
    Path(username): Path<String>,
) -> Response {
    let username = match Username::parse(&username) {
        Ok(username) => username,
        Err(error) => return error_response(&error),
    };
    match state
        .accounts
        .revoke_tokens_and_oauth(&admin, &username)
        .await
    {
        Ok(()) => account_ok(),
        Err(error) => error_response(&error),
    }
}

async fn change_own_password(
    State(state): State<AppState>,
    caller: SessionCaller,
    body: Bytes,
) -> Response {
    let input: ChangePasswordInput = match parse_body(&body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    match state
        .accounts
        .change_own_password(
            caller.session(),
            Password::new(input.current_password),
            Password::new(input.new_password),
        )
        .await
    {
        Ok(()) => account_ok(),
        Err(error) => error_response(&error),
    }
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

async fn repo_keys(body: Bytes) -> Response {
    let input: RepoKeysInput = match parse_body(&body) {
        Ok(input) => input,
        Err(error) => return error_response(&error),
    };
    let keys = input
        .values
        .iter()
        .map(|value| {
            RepoKey::parse(value)
                .ok()
                .map(|key| key.as_str().to_owned())
        })
        .collect();
    Json(RepoKeysOutput { keys }).into_response()
}

async fn openapi_document() -> Json<serde_json::Value> {
    Json(crate::openapi::document())
}

async fn events(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    headers: HeaderMap,
) -> Response {
    let access = match auth.access() {
        Ok(access) => access,
        Err(error) => return error_response(&error),
    };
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

async fn backup(State(state): State<AppState>, _admin: AdminApi) -> Response {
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
                error: error.message(),
            }),
        )
            .into_response(),
    }
}

async fn media(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<AttachmentId>,
) -> Response {
    let access = match auth.access() {
        Ok(access) => access,
        Err(error) => return error_response(&error),
    };
    let scope = access.read_scope();
    let media_dir = state.config.data.media();
    let contents = read_attachment_file(&state.db, &media_dir, &id, &scope).await;
    media_response(contents)
}

async fn deleted_media(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Path(id): Path<AttachmentId>,
) -> Response {
    let access = match auth.access() {
        Ok(access) => access,
        Err(error) => return error_response(&error),
    };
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
    let mut response = Response::new(Body::from(error.message()));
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
