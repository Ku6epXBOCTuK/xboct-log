use std::{fmt, net::IpAddr, path::Path, sync::Arc};

use argon2::{Argon2, PasswordHash, PasswordHasher as _, PasswordVerifier};
use axum::http::{HeaderMap, header};
use chrono::Utc;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use xboct_log_core::{
    Access, ActivitySource, Actor, AppError, Config, Db, InstanceRole, MissingEntity, Principal,
    ProjectId, ProjectRole, RequestMeta, Result, SqliteWriteResult,
};

pub const TOKEN_HEADER: &str = "x-xboct-token";
pub const COOKIE_NAME: &str = "xboct_session";
const MACHINE_TOKEN_PREFIX: &str = "xbl_pat_";

const USERNAME_MAX_LENGTH: usize = 128;
const TOKEN_NAME_MAX_LENGTH: usize = 128;
const PASSWORD_MIN_LENGTH: usize = 12;
const TOKEN_BYTES: usize = 32;

struct UserRef<'a>(&'a str);

impl fmt::Display for UserRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl MissingEntity for UserRef<'_> {
    const ENTITY: &'static str = "user";
}

struct GrantRef<'a> {
    username: &'a str,
    project_id: &'a str,
}

impl fmt::Display for GrantRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} on {}", self.username, self.project_id)
    }
}

impl MissingEntity for GrantRef<'_> {
    const ENTITY: &'static str = "grant";
}

struct TokenRef<'a>(&'a str);

impl fmt::Display for TokenRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl MissingEntity for TokenRef<'_> {
    const ENTITY: &'static str = "token";
}

// NOTE: unknown users verify this hash so their work matches a wrong password.
const DUMMY_PASSWORD: &str = "xboct-log dummy password";

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct SessionId(String);

impl SessionId {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn generate() -> Result<Self> {
        Ok(Self(random_hex(TOKEN_BYTES)?))
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl MissingEntity for SessionId {
    const ENTITY: &'static str = "session";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SessionSummary {
    pub id: SessionId,
    pub created_at: i64,
    pub expires_at: i64,
}

pub struct IssuedSession {
    pub session: SessionSummary,
    pub token: String,
}

impl fmt::Debug for IssuedSession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("IssuedSession")
            .field("session", &self.session)
            .field("token", &"[redacted]")
            .finish()
    }
}

#[derive(Clone)]
pub(crate) enum Credential {
    TokenHeader(String),
    Bearer(String),
    CookieSession(String),
}

impl Credential {
    pub(crate) fn is_cookie(&self) -> bool {
        matches!(self, Self::CookieSession(_))
    }
}

impl fmt::Debug for Credential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TokenHeader(_) => formatter.write_str("TokenHeader([redacted])"),
            Self::Bearer(_) => formatter.write_str("Bearer([redacted])"),
            Self::CookieSession(_) => formatter.write_str("CookieSession([redacted])"),
        }
    }
}

pub(crate) fn parse_credential(headers: &HeaderMap) -> Option<Credential> {
    if let Some(value) = headers
        .get(TOKEN_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Some(Credential::TokenHeader(value.to_owned()));
    }
    if let Some(value) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(bearer_token)
    {
        return Some(Credential::Bearer(value.to_owned()));
    }
    cookie_token(headers).map(Credential::CookieSession)
}

#[derive(Clone)]
pub(crate) struct AuthenticatedSession {
    id: SessionId,
    principal: Principal,
}

impl AuthenticatedSession {
    fn id(&self) -> &SessionId {
        &self.id
    }
}

#[derive(Clone)]
pub(crate) enum ApiCredential {
    Session(AuthenticatedSession),
    MachineToken(Principal),
}

impl ApiCredential {
    pub(crate) fn principal(&self) -> &Principal {
        match self {
            Self::Session(session) => &session.principal,
            Self::MachineToken(principal) => principal,
        }
    }
}

#[derive(Clone)]
pub(crate) enum McpCredential {
    Api(ApiCredential),
    OAuth { principal: Principal },
}

impl McpCredential {
    pub(crate) fn principal(&self) -> &Principal {
        match self {
            Self::Api(credential) => credential.principal(),
            Self::OAuth { principal } => principal,
        }
    }
}

fn bearer_token(value: &str) -> Option<&str> {
    let mut parts = value.split_whitespace();
    let scheme = parts.next()?;
    let token = parts.next()?;
    (scheme.eq_ignore_ascii_case("Bearer") && parts.next().is_none()).then_some(token)
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AuthMode {
    Local,
    Required,
}

impl AuthMode {
    pub fn from_has_users(has_users: bool) -> Self {
        if has_users {
            Self::Required
        } else {
            Self::Local
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct UserAccount {
    pub username: String,
    pub role: InstanceRole,
    pub projects: Vec<UserProjectGrant>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UserProjectGrant {
    pub project_id: ProjectId,
    pub role: ProjectRole,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserToken {
    pub id: String,
    pub name: String,
    pub created_at: i64,
}

pub struct IssuedUserToken {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub token: String,
}

impl fmt::Debug for IssuedUserToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("IssuedUserToken")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("created_at", &self.created_at)
            .field("token", &"[redacted]")
            .finish()
    }
}

#[derive(Clone)]
pub(crate) enum AuthContext {
    Local,
    Required { credential: Option<ApiCredential> },
}

impl AuthContext {
    pub(crate) fn mode(&self) -> AuthMode {
        match self {
            Self::Local => AuthMode::Local,
            Self::Required { .. } => AuthMode::Required,
        }
    }

    pub(crate) fn principal(&self) -> Option<&Principal> {
        match self {
            Self::Local => None,
            Self::Required { credential } => credential.as_ref().map(ApiCredential::principal),
        }
    }

    pub(crate) fn access(&self) -> Result<Access> {
        match self {
            Self::Local => Ok(Access::local()),
            Self::Required {
                credential: Some(credential),
            } => Ok(Access::user(credential.principal().clone())),
            Self::Required { credential: None } => Err(AppError::unauthorized("sign in required")),
        }
    }
}

#[derive(Clone)]
pub(crate) struct LoginAttempt {
    pub(crate) source: IpAddr,
    pub(crate) username: String,
    pub(crate) password: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AuthOutcome {
    Authenticated(Actor),
    Rejected,
    Throttled { retry_after_secs: i64 },
}

#[derive(Debug, Clone, Copy)]
struct LoginLimits {
    max_per_source: i64,
    max_per_user: i64,
    window_secs: i64,
}

impl From<&Config> for LoginLimits {
    fn from(config: &Config) -> Self {
        Self {
            max_per_source: config.login_max_per_source,
            max_per_user: config.login_max_per_user,
            window_secs: config.login_window_secs,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct AttemptWindow {
    failures: i64,
    started_at: i64,
}

pub(crate) fn request_meta(
    source: ActivitySource,
    client: Option<String>,
    actor: Option<Actor>,
    instance_id: &str,
) -> RequestMeta {
    RequestMeta {
        source,
        client,
        actor,
        instance_id: instance_id.to_owned(),
    }
}

struct PasswordHasher {
    permits: Arc<Semaphore>,
}

impl PasswordHasher {
    fn new() -> Self {
        let permits = std::thread::available_parallelism()
            .map(|value| value.get())
            .unwrap_or(1);
        Self {
            permits: Arc::new(Semaphore::new(permits)),
        }
    }

    async fn hash(&self, password: String) -> Result<String> {
        let permit = self.acquire().await?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            Argon2::default()
                .hash_password(password.as_bytes())
                .map(|hash| hash.to_string())
                .map_err(|error| AppError::unexpected(format!("cannot hash password: {error}")))
        })
        .await
        .map_err(password_task_failed)?
    }

    async fn verify(&self, password: String, encoded: String) -> Result<bool> {
        let permit = self.acquire().await?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let parsed = PasswordHash::new(&encoded)
                .map_err(|error| AppError::unexpected(format!("invalid password hash: {error}")))?;
            Ok(Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok())
        })
        .await
        .map_err(password_task_failed)?
    }

    async fn acquire(&self) -> Result<tokio::sync::OwnedSemaphorePermit> {
        self.permits.clone().acquire_owned().await.map_err(|error| {
            AppError::unexpected(format!("password hashing is unavailable: {error}"))
        })
    }
}

fn password_task_failed(error: tokio::task::JoinError) -> AppError {
    AppError::unexpected(format!("password task failed: {error}"))
}

pub struct AuthStore {
    db: Db,
    ttl_secs: i64,
    dummy_hash: String,
    login: LoginLimits,
    passwords: PasswordHasher,
}

static AUTH_MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

async fn users_have_role_column(db: &Db) -> Result<bool> {
    use sqlx::Row;
    let rows = sqlx::query("PRAGMA table_info(users)")
        .fetch_all(db.pool())
        .await?;
    Ok(rows
        .iter()
        .any(|row| row.get::<String, _>("name") == "role"))
}

impl AuthStore {
    pub async fn open(path: impl AsRef<Path>, config: &Config) -> Result<Self> {
        let db = Db::open(path).await?;
        let legacy_users = db.table_exists("users").await? && !users_have_role_column(&db).await?;
        AUTH_MIGRATOR
            .run(db.pool())
            .await
            .map_err(|error| AppError::unexpected(format!("auth migration failed: {error}")))?;
        if legacy_users {
            sqlx::query("UPDATE users SET role = 'admin'")
                .execute(db.pool())
                .await?;
        }
        let passwords = PasswordHasher::new();
        let dummy_hash = passwords.hash(DUMMY_PASSWORD.to_owned()).await?;
        Ok(Self {
            db,
            ttl_secs: config.session_ttl_secs,
            dummy_hash,
            login: LoginLimits::from(config),
            passwords,
        })
    }

    pub async fn close(&self) {
        self.db.pool().close().await;
    }

    pub async fn mode(&self) -> Result<AuthMode> {
        let has_users: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users)")
            .fetch_one(self.db.pool())
            .await?;
        Ok(AuthMode::from_has_users(has_users != 0))
    }

    pub async fn admin_count(&self) -> Result<i64> {
        sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE role = 'admin'")
            .fetch_one(self.db.pool())
            .await
            .map_err(Into::into)
    }

    pub async fn list_accounts(&self) -> Result<Vec<UserAccount>> {
        let users: Vec<(String, String, String)> =
            sqlx::query_as("SELECT id, username, role FROM users ORDER BY username COLLATE NOCASE")
                .fetch_all(self.db.pool())
                .await?;
        let mut accounts = Vec::with_capacity(users.len());
        for (id, username, role) in users {
            let grants: Vec<(String, String)> = sqlx::query_as(
                "SELECT project_id, role FROM project_grants WHERE user_id = ? ORDER BY project_id COLLATE NOCASE",
            )
            .bind(&id)
            .fetch_all(self.db.pool())
            .await?;
            accounts.push(UserAccount {
                username,
                role: InstanceRole::try_from(role.as_str()).map_err(AppError::unexpected)?,
                projects: grants
                    .into_iter()
                    .map(|(project_id, role)| {
                        Ok(UserProjectGrant {
                            project_id: ProjectId::new(project_id),
                            role: ProjectRole::try_from(role.as_str())
                                .map_err(AppError::unexpected)?,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?,
            });
        }
        Ok(accounts)
    }

    pub async fn list_users(&self) -> Result<Vec<String>> {
        Ok(self
            .list_accounts()
            .await?
            .into_iter()
            .map(|account| account.username)
            .collect())
    }

    pub async fn create_user(&self, username: &str, password: &str) -> Result<Actor> {
        self.create_user_with(username, password, None).await
    }

    pub async fn create_user_with_role(
        &self,
        username: &str,
        password: &str,
        role: InstanceRole,
    ) -> Result<Actor> {
        self.create_user_with(username, password, Some(role)).await
    }

    async fn create_user_with(
        &self,
        username: &str,
        password: &str,
        role: Option<InstanceRole>,
    ) -> Result<Actor> {
        let username = validate_username(username)?;
        validate_password(password)?;
        let hash = self.passwords.hash(password.to_owned()).await?;
        let id = random_hex(TOKEN_BYTES)?;
        let mut tx = self.db.begin().await?;
        let role = match role {
            Some(role) => role,
            None => {
                let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
                    .fetch_one(&mut *tx)
                    .await?;
                if count == 0 {
                    InstanceRole::Admin
                } else {
                    InstanceRole::Member
                }
            }
        };
        sqlx::query(
            "INSERT INTO users (id, username, password_hash, role, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&username)
        .bind(hash)
        .bind(role.as_str())
        .bind(now_secs())
        .execute(&mut *tx)
        .await
        .conflict_with(format!("user already exists: {username}"))?;
        tx.commit().await?;
        Ok(Actor::new(id, username))
    }

    pub(crate) async fn put_project_grant(
        &self,
        username: &str,
        project_id: &str,
        role: ProjectRole,
    ) -> Result<()> {
        let user_id: Option<String> =
            sqlx::query_scalar("SELECT id FROM users WHERE username = ? COLLATE NOCASE")
                .bind(username.trim())
                .fetch_optional(self.db.pool())
                .await?;
        let Some(user_id) = user_id else {
            return Err(AppError::missing(&UserRef(username.trim())));
        };
        sqlx::query(
            "INSERT INTO project_grants (user_id, project_id, role) VALUES (?, ?, ?)
             ON CONFLICT(user_id, project_id) DO UPDATE SET role = excluded.role",
        )
        .bind(&user_id)
        .bind(project_id)
        .bind(role.as_str())
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn set_instance_role(&self, username: &str, role: InstanceRole) -> Result<()> {
        let username = username.trim();
        let updated = sqlx::query(
            "UPDATE users SET role = ?
             WHERE username = ? COLLATE NOCASE
               AND (? = 'admin' OR role <> 'admin'
                    OR (SELECT COUNT(*) FROM users WHERE role = 'admin') > 1)",
        )
        .bind(role.as_str())
        .bind(username)
        .bind(role.as_str())
        .execute(self.db.pool())
        .await?;
        if updated.rows_affected() > 0 {
            return Ok(());
        }
        let current: Option<String> =
            sqlx::query_scalar("SELECT role FROM users WHERE username = ? COLLATE NOCASE")
                .bind(username)
                .fetch_optional(self.db.pool())
                .await?;
        match current {
            None => Err(AppError::missing(&UserRef(username))),
            Some(_) => Err(AppError::conflict("cannot demote the last administrator")),
        }
    }

    pub async fn remove_project_grant(&self, username: &str, project_id: &str) -> Result<()> {
        let result = sqlx::query(
            "DELETE FROM project_grants WHERE user_id = (SELECT id FROM users WHERE username = ? COLLATE NOCASE) AND project_id = ? COLLATE NOCASE",
        )
        .bind(username.trim())
        .bind(project_id.trim())
        .execute(self.db.pool())
        .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::missing(&GrantRef {
                username: username.trim(),
                project_id: project_id.trim(),
            }));
        }
        Ok(())
    }

    pub async fn principal_for_actor(&self, actor: Actor) -> Result<Principal> {
        let role: Option<String> = sqlx::query_scalar("SELECT role FROM users WHERE id = ?")
            .bind(&actor.id)
            .fetch_optional(self.db.pool())
            .await?;
        let Some(role) = role else {
            return Err(AppError::missing(&UserRef(&actor.id)));
        };
        let grants: Vec<(String, String)> =
            sqlx::query_as("SELECT project_id, role FROM project_grants WHERE user_id = ?")
                .bind(&actor.id)
                .fetch_all(self.db.pool())
                .await?;
        let projects = grants
            .into_iter()
            .map(|(project_id, role)| {
                Ok((
                    ProjectId::new(project_id),
                    ProjectRole::try_from(role.as_str()).map_err(AppError::unexpected)?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Principal::new(
            actor,
            InstanceRole::try_from(role.as_str()).map_err(AppError::unexpected)?,
            projects,
        ))
    }

    pub(crate) fn db(&self) -> &Db {
        &self.db
    }

    pub(crate) async fn resolve_credential(
        &self,
        credential: &Credential,
    ) -> Result<Option<ApiCredential>> {
        match credential {
            Credential::CookieSession(token) => Ok(self
                .resolve_session(token)
                .await?
                .map(ApiCredential::Session)),
            Credential::TokenHeader(token) | Credential::Bearer(token) => {
                self.resolve_header_credential(token).await
            }
        }
    }

    async fn resolve_header_credential(&self, token: &str) -> Result<Option<ApiCredential>> {
        if let Some(session) = self.resolve_session(token).await? {
            return Ok(Some(ApiCredential::Session(session)));
        }
        Ok(self
            .resolve_machine_token(token)
            .await?
            .map(ApiCredential::MachineToken))
    }

    pub(crate) async fn resolve_mcp_credential(
        &self,
        credential: &Credential,
        resource: &str,
    ) -> Result<Option<McpCredential>> {
        match credential {
            Credential::CookieSession(token) => Ok(self
                .resolve_session(token)
                .await?
                .map(|session| McpCredential::Api(ApiCredential::Session(session)))),
            Credential::TokenHeader(_) => Ok(self
                .resolve_credential(credential)
                .await?
                .map(McpCredential::Api)),
            Credential::Bearer(token) => {
                if let Some(oauth) =
                    crate::oauth::store::resolve_access_token(self, token, resource).await?
                {
                    return Ok(Some(oauth));
                }
                Ok(self
                    .resolve_credential(credential)
                    .await?
                    .map(McpCredential::Api))
            }
        }
    }

    async fn resolve_session(&self, token: &str) -> Result<Option<AuthenticatedSession>> {
        let token_hash = hex_digest(token.as_bytes());
        let Some((id, actor, expires_at)) = self.session_from_db(&token_hash).await? else {
            return Ok(None);
        };
        if expires_at <= now_secs() {
            self.delete_session(&id).await?;
            return Ok(None);
        }
        let Some(principal) = self.principal_if_present(actor).await? else {
            return Ok(None);
        };
        Ok(Some(AuthenticatedSession { id, principal }))
    }

    async fn resolve_machine_token(&self, token: &str) -> Result<Option<Principal>> {
        let token_hash = hex_digest(token.as_bytes());
        let row: Option<(String, String)> = sqlx::query_as(
            "SELECT users.id, users.username
             FROM user_tokens JOIN users ON users.id = user_tokens.user_id
             WHERE user_tokens.token_hash = ?",
        )
        .bind(&token_hash)
        .fetch_optional(self.db.pool())
        .await?;
        let Some((id, name)) = row else {
            return Ok(None);
        };
        self.principal_if_present(Actor::new(id, name)).await
    }

    async fn principal_if_present(&self, actor: Actor) -> Result<Option<Principal>> {
        match self.principal_for_actor(actor).await {
            Ok(principal) => Ok(Some(principal)),
            Err(error) if error.kind() == xboct_log_core::AppErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub async fn create_user_token(&self, username: &str, name: &str) -> Result<IssuedUserToken> {
        let username = username.trim();
        let name = validate_token_name(name)?;
        let user_id: Option<String> =
            sqlx::query_scalar("SELECT id FROM users WHERE username = ? COLLATE NOCASE")
                .bind(username)
                .fetch_optional(self.db.pool())
                .await?;
        let Some(user_id) = user_id else {
            return Err(AppError::missing(&UserRef(username)));
        };
        let id = random_hex(TOKEN_BYTES)?;
        let token = format!("{MACHINE_TOKEN_PREFIX}{}", random_hex(TOKEN_BYTES)?);
        let token_hash = hex_digest(token.as_bytes());
        let created_at = now_secs();
        sqlx::query(
            "INSERT INTO user_tokens (id, user_id, name, token_hash, created_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&user_id)
        .bind(&name)
        .bind(&token_hash)
        .bind(created_at)
        .execute(self.db.pool())
        .await
        .conflict_with(format!("token name already exists: {name}"))?;
        Ok(IssuedUserToken {
            id,
            name,
            created_at,
            token,
        })
    }

    pub async fn list_user_tokens(&self, username: &str) -> Result<Vec<UserToken>> {
        let username = username.trim();
        let user_id: Option<String> =
            sqlx::query_scalar("SELECT id FROM users WHERE username = ? COLLATE NOCASE")
                .bind(username)
                .fetch_optional(self.db.pool())
                .await?;
        let Some(user_id) = user_id else {
            return Err(AppError::missing(&UserRef(username)));
        };
        let rows: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT id, name, created_at FROM user_tokens
             WHERE user_id = ? ORDER BY name COLLATE NOCASE, id",
        )
        .bind(&user_id)
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, name, created_at)| UserToken {
                id,
                name,
                created_at,
            })
            .collect())
    }

    pub async fn revoke_user_token(&self, token_id: &str) -> Result<()> {
        let token_id = token_id.trim();
        let result = sqlx::query("DELETE FROM user_tokens WHERE id = ?")
            .bind(token_id)
            .execute(self.db.pool())
            .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::missing(&TokenRef(token_id)));
        }
        Ok(())
    }

    pub async fn reset_password(&self, username: &str, password: &str) -> Result<()> {
        validate_password(password)?;
        let hash = self.passwords.hash(password.to_owned()).await?;
        let mut tx = self.db.begin().await?;
        let updated =
            sqlx::query("UPDATE users SET password_hash = ? WHERE username = ? COLLATE NOCASE")
                .bind(hash)
                .bind(username.trim())
                .execute(&mut *tx)
                .await?;
        if updated.rows_affected() == 0 {
            return Err(AppError::missing(&UserRef(username.trim())));
        }
        sqlx::query(
            "DELETE FROM auth_sessions WHERE user_id = (SELECT id FROM users WHERE username = ? COLLATE NOCASE)",
        )
        .bind(username.trim())
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM user_tokens WHERE user_id = (SELECT id FROM users WHERE username = ? COLLATE NOCASE)",
        )
        .bind(username.trim())
        .execute(&mut *tx)
        .await?;
        let user_id: String =
            sqlx::query_scalar("SELECT id FROM users WHERE username = ? COLLATE NOCASE")
                .bind(username.trim())
                .fetch_one(&mut *tx)
                .await?;
        let now = now_secs();
        sqlx::query(
            "UPDATE oauth_grants SET revoked_at = ? WHERE user_id = ? AND revoked_at IS NULL",
        )
        .bind(now)
        .bind(&user_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM oauth_tokens WHERE user_id = ?")
            .bind(&user_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM oauth_codes WHERE user_id = ?")
            .bind(&user_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM oauth_requests WHERE user_id = ?")
            .bind(&user_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    pub(crate) async fn authenticate(&self, attempt: LoginAttempt) -> Result<AuthOutcome> {
        let username = attempt.username.trim().to_ascii_lowercase();
        let source = attempt.source.to_string();
        let now = now_secs();
        let source_attempt = self.record_source_attempt(&source, now).await?;
        let user_attempt = self.record_user_attempt(&source, &username, now).await?;
        self.prune_attempts(now).await?;
        if let Some(retry_after_secs) = self.throttled_for(&source_attempt, &user_attempt, now) {
            return Ok(AuthOutcome::Throttled { retry_after_secs });
        }

        let row: Option<(String, String, String)> = sqlx::query_as(
            "SELECT id, username, password_hash FROM users WHERE username = ? COLLATE NOCASE",
        )
        .bind(&username)
        .fetch_optional(self.db.pool())
        .await?;
        let Some((id, name, hash)) = row else {
            self.passwords
                .verify(attempt.password, self.dummy_hash.clone())
                .await?;
            return Ok(AuthOutcome::Rejected);
        };
        if !self.passwords.verify(attempt.password, hash).await? {
            return Ok(AuthOutcome::Rejected);
        }
        sqlx::query("DELETE FROM auth_login_user_attempts WHERE source = ? AND username = ?")
            .bind(&source)
            .bind(&username)
            .execute(self.db.pool())
            .await?;
        Ok(AuthOutcome::Authenticated(Actor::new(id, name)))
    }

    pub async fn clear_login_attempts(&self, username: &str) -> Result<()> {
        sqlx::query("DELETE FROM auth_login_user_attempts WHERE username = ?")
            .bind(username.trim().to_ascii_lowercase())
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    async fn record_source_attempt(&self, source: &str, now: i64) -> Result<AttemptWindow> {
        let cutoff = now.saturating_sub(self.login.window_secs);
        let (failures, started_at): (i64, i64) = sqlx::query_as(
            "INSERT INTO auth_login_source_attempts (source, failures, window_started_at)
             VALUES (?, 1, ?)
             ON CONFLICT(source) DO UPDATE SET
                 failures = CASE WHEN auth_login_source_attempts.window_started_at <= ? THEN 1
                     ELSE auth_login_source_attempts.failures + 1 END,
                 window_started_at = CASE WHEN auth_login_source_attempts.window_started_at <= ? THEN ?
                     ELSE auth_login_source_attempts.window_started_at END
             RETURNING failures, window_started_at",
        )
        .bind(source)
        .bind(now)
        .bind(cutoff)
        .bind(cutoff)
        .bind(now)
        .fetch_one(self.db.pool())
        .await?;
        Ok(AttemptWindow {
            failures,
            started_at,
        })
    }

    async fn record_user_attempt(
        &self,
        source: &str,
        username: &str,
        now: i64,
    ) -> Result<AttemptWindow> {
        let cutoff = now.saturating_sub(self.login.window_secs);
        let (failures, started_at): (i64, i64) = sqlx::query_as(
            "INSERT INTO auth_login_user_attempts (source, username, failures, window_started_at)
             VALUES (?, ?, 1, ?)
             ON CONFLICT(source, username) DO UPDATE SET
                 failures = CASE WHEN auth_login_user_attempts.window_started_at <= ? THEN 1
                     ELSE auth_login_user_attempts.failures + 1 END,
                 window_started_at = CASE WHEN auth_login_user_attempts.window_started_at <= ? THEN ?
                     ELSE auth_login_user_attempts.window_started_at END
             RETURNING failures, window_started_at",
        )
        .bind(source)
        .bind(username)
        .bind(now)
        .bind(cutoff)
        .bind(cutoff)
        .bind(now)
        .fetch_one(self.db.pool())
        .await?;
        Ok(AttemptWindow {
            failures,
            started_at,
        })
    }

    async fn prune_attempts(&self, now: i64) -> Result<()> {
        let cutoff = now.saturating_sub(self.login.window_secs);
        sqlx::query("DELETE FROM auth_login_source_attempts WHERE window_started_at < ?")
            .bind(cutoff)
            .execute(self.db.pool())
            .await?;
        sqlx::query("DELETE FROM auth_login_user_attempts WHERE window_started_at < ?")
            .bind(cutoff)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    fn throttled_for(&self, source: &AttemptWindow, user: &AttemptWindow, now: i64) -> Option<i64> {
        let source_over = source.failures > self.login.max_per_source;
        let user_over = user.failures > self.login.max_per_user;
        if !source_over && !user_over {
            return None;
        }
        let started_at = if source_over {
            source.started_at
        } else {
            user.started_at
        };
        Some((started_at + self.login.window_secs - now).max(1))
    }

    pub async fn create_session(&self, actor: &Actor) -> Result<IssuedSession> {
        let id = SessionId::generate()?;
        let token = random_hex(TOKEN_BYTES)?;
        let token_hash = hex_digest(token.as_bytes());
        let now = now_secs();
        let expires_at = now + self.ttl_secs;
        sqlx::query(
            "INSERT INTO auth_sessions (id, token_hash, user_id, created_at, expires_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id.as_str())
        .bind(token_hash)
        .bind(&actor.id)
        .bind(now)
        .bind(expires_at)
        .execute(self.db.pool())
        .await?;
        Ok(IssuedSession {
            session: SessionSummary {
                id,
                created_at: now,
                expires_at,
            },
            token,
        })
    }

    pub async fn list_sessions(&self, username: &str) -> Result<Vec<SessionSummary>> {
        let username = username.trim();
        let user_id: Option<String> =
            sqlx::query_scalar("SELECT id FROM users WHERE username = ? COLLATE NOCASE")
                .bind(username)
                .fetch_optional(self.db.pool())
                .await?;
        let Some(user_id) = user_id else {
            return Err(AppError::missing(&UserRef(username)));
        };
        let rows: Vec<(String, i64, i64)> = sqlx::query_as(
            "SELECT id, created_at, expires_at FROM auth_sessions
             WHERE user_id = ? AND expires_at > ?
             ORDER BY created_at DESC, id",
        )
        .bind(&user_id)
        .bind(now_secs())
        .fetch_all(self.db.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, created_at, expires_at)| SessionSummary {
                id: SessionId::new(id),
                created_at,
                expires_at,
            })
            .collect())
    }

    pub async fn revoke_session(&self, id: &SessionId) -> Result<()> {
        let result = sqlx::query("DELETE FROM auth_sessions WHERE id = ?")
            .bind(id.as_str())
            .execute(self.db.pool())
            .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::missing(id));
        }
        Ok(())
    }

    pub(crate) async fn revoke_credential_session(&self, credential: &Credential) -> Result<()> {
        if let Some(ApiCredential::Session(session)) = self.resolve_credential(credential).await? {
            self.delete_session(session.id()).await?;
        }
        Ok(())
    }

    async fn delete_session(&self, id: &SessionId) -> Result<()> {
        sqlx::query("DELETE FROM auth_sessions WHERE id = ?")
            .bind(id.as_str())
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    async fn session_from_db(&self, token_hash: &str) -> Result<Option<(SessionId, Actor, i64)>> {
        let row: Option<(String, String, String, i64)> = sqlx::query_as(
            "SELECT sessions.id, users.id, users.username, sessions.expires_at
             FROM auth_sessions sessions
             JOIN users ON users.id = sessions.user_id
             WHERE sessions.token_hash = ?",
        )
        .bind(token_hash)
        .fetch_optional(self.db.pool())
        .await?;
        Ok(row.map(|(id, user_id, username, expires_at)| {
            (
                SessionId::new(id),
                Actor::new(user_id, username),
                expires_at,
            )
        }))
    }
}

fn validate_username(username: &str) -> Result<String> {
    let name = username.trim();
    if name.is_empty() || name.chars().count() > USERNAME_MAX_LENGTH {
        return Err(AppError::validation(format!(
            "username must be 1 to {USERNAME_MAX_LENGTH} characters"
        )));
    }
    if name.chars().any(|character| character.is_control()) {
        return Err(AppError::validation(
            "username contains a control character",
        ));
    }
    Ok(name.to_owned())
}

fn validate_token_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > TOKEN_NAME_MAX_LENGTH {
        return Err(AppError::validation(format!(
            "token name must be 1 to {TOKEN_NAME_MAX_LENGTH} characters"
        )));
    }
    if name.chars().any(|character| character.is_control()) {
        return Err(AppError::validation(
            "token name contains a control character",
        ));
    }
    Ok(name.to_owned())
}

fn validate_password(password: &str) -> Result<()> {
    if password.chars().count() < PASSWORD_MIN_LENGTH {
        return Err(AppError::validation(format!(
            "password must be at least {PASSWORD_MIN_LENGTH} characters"
        )));
    }
    if password.len() > 4096 {
        return Err(AppError::validation("password is too long"));
    }
    Ok(())
}

fn hex_digest(value: &[u8]) -> String {
    Sha256::digest(value)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn random_hex(bytes: usize) -> Result<String> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer).map_err(|error| {
        AppError::unexpected(format!("cannot generate a random value: {error}"))
    })?;
    Ok(buffer.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn now_secs() -> i64 {
    Utc::now().timestamp()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use xboct_log_test_support::scratch_dir;

    fn test_config(ttl_secs: i64) -> Config {
        let mut config =
            Config::from_lookup(xboct_log_core::DataDir::new(".").unwrap(), |_| None).unwrap();
        config.session_ttl_secs = ttl_secs;
        config
    }

    fn session_credential(token: &str) -> Credential {
        Credential::TokenHeader(token.to_owned())
    }

    fn machine_credential(token: &str) -> Credential {
        Credential::Bearer(token.to_owned())
    }

    fn attempt(username: &str, password: &str) -> LoginAttempt {
        LoginAttempt {
            source: "127.0.0.1".parse().unwrap(),
            username: username.to_owned(),
            password: password.to_owned(),
        }
    }

    async fn store() -> AuthStore {
        let dir = scratch_dir("auth-store");
        AuthStore::open(dir.join("auth.db"), &test_config(3600))
            .await
            .unwrap()
    }

    #[test]
    fn derives_the_mode_from_has_users() {
        assert_eq!(AuthMode::from_has_users(false), AuthMode::Local);
        assert_eq!(AuthMode::from_has_users(true), AuthMode::Required);
    }

    #[tokio::test]
    async fn hashes_passwords_and_never_stores_tokens_in_clear_text() {
        let store = store().await;
        assert_eq!(store.mode().await.unwrap(), AuthMode::Local);

        let actor = store
            .create_user("Alice", "correct horse battery")
            .await
            .unwrap();
        assert_eq!(actor.name, "Alice");
        assert_eq!(store.mode().await.unwrap(), AuthMode::Required);
        assert_eq!(store.list_users().await.unwrap(), vec!["Alice".to_string()]);

        assert_eq!(
            store
                .authenticate(attempt("alice", "wrong password"))
                .await
                .unwrap(),
            AuthOutcome::Rejected
        );
        assert_eq!(
            store
                .authenticate(attempt("ALICE", "correct horse battery"))
                .await
                .unwrap(),
            AuthOutcome::Authenticated(actor.clone())
        );

        let issued = store.create_session(&actor).await.unwrap();
        let token = issued.token;
        assert_ne!(token, "correct horse battery");
        assert_eq!(
            store
                .resolve_credential(&session_credential(&token))
                .await
                .unwrap()
                .map(|credential| credential.principal().actor().clone()),
            Some(actor.clone())
        );

        let hashes: Vec<String> = sqlx::query_scalar("SELECT password_hash FROM users")
            .fetch_all(store.db.pool())
            .await
            .unwrap();
        assert!(hashes[0].starts_with("$argon2id$"));
        assert!(!hashes[0].contains("correct horse battery"));
        let stored: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM auth_sessions")
            .fetch_all(store.db.pool())
            .await
            .unwrap();
        assert!(!stored[0].contains(&token));

        store.revoke_session(&issued.session.id).await.unwrap();
        assert!(
            store
                .resolve_credential(&session_credential(&token))
                .await
                .unwrap()
                .is_none()
        );
        store.close().await;
    }

    #[tokio::test]
    async fn sessions_expose_public_ids_without_secrets() {
        let store = store().await;
        let actor = store
            .create_user("alice", "correct horse battery")
            .await
            .unwrap();
        let issued = store.create_session(&actor).await.unwrap();
        assert_eq!(issued.session.id.as_str().len(), TOKEN_BYTES * 2);
        assert_ne!(issued.session.id.as_str(), issued.token);
        assert!(
            issued
                .session
                .id
                .as_str()
                .chars()
                .all(|c| c.is_ascii_hexdigit())
        );

        let stored: Vec<(String, String)> =
            sqlx::query_as("SELECT id, token_hash FROM auth_sessions")
                .fetch_all(store.db.pool())
                .await
                .unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].0, issued.session.id.as_str());
        assert_eq!(stored[0].1, hex_digest(issued.token.as_bytes()));
        assert_ne!(stored[0].1, issued.token);

        let listed = store.list_sessions("ALICE").await.unwrap();
        assert_eq!(listed, vec![issued.session.clone()]);
        let value = serde_json::to_value(&listed[0]).unwrap();
        let map = value.as_object().unwrap();
        assert_eq!(map.len(), 3);
        assert_eq!(map["id"], issued.session.id.as_str());
        assert!(map.contains_key("created_at"));
        assert!(map.contains_key("expires_at"));
        assert!(!value.to_string().contains(&issued.token));
        assert!(!value.to_string().contains(&stored[0].1));

        let credential = store
            .resolve_credential(&session_credential(&issued.token))
            .await
            .unwrap()
            .unwrap();
        match credential {
            ApiCredential::Session(session) => {
                assert_eq!(session.id(), &issued.session.id);
                assert_eq!(session.principal.actor(), &actor);
            }
            ApiCredential::MachineToken(_) => panic!("session token resolved as a machine token"),
        }

        store.revoke_session(&issued.session.id).await.unwrap();
        assert!(store.list_sessions("alice").await.unwrap().is_empty());
        let error = store.revoke_session(&issued.session.id).await.unwrap_err();
        assert_eq!(error.kind(), xboct_log_core::AppErrorKind::NotFound);
        let error = store.list_sessions("missing").await.unwrap_err();
        assert_eq!(error.kind(), xboct_log_core::AppErrorKind::NotFound);
        store.close().await;
    }

    #[tokio::test]
    async fn migration_assigns_public_ids_to_existing_sessions() {
        let dir = scratch_dir("auth-session-migration");
        let path = dir.join("auth.db");
        let config = test_config(3600);
        let store = AuthStore::open(&path, &config).await.unwrap();
        let actor = store
            .create_user("alice", "correct horse battery")
            .await
            .unwrap();
        sqlx::query("DROP TABLE auth_sessions")
            .execute(store.db.pool())
            .await
            .unwrap();
        sqlx::query(
            "CREATE TABLE auth_sessions (
                token_hash TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                username TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                expires_at INTEGER NOT NULL,
                FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
            )",
        )
        .execute(store.db.pool())
        .await
        .unwrap();
        sqlx::query("CREATE INDEX idx_auth_sessions_user ON auth_sessions(user_id)")
            .execute(store.db.pool())
            .await
            .unwrap();
        let now = now_secs();
        let mut tokens = Vec::new();
        for offset in 0..2 {
            let token = random_hex(TOKEN_BYTES).unwrap();
            sqlx::query(
                "INSERT INTO auth_sessions (token_hash, user_id, username, created_at, expires_at)
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(hex_digest(token.as_bytes()))
            .bind(&actor.id)
            .bind(&actor.name)
            .bind(now + offset)
            .bind(now + 3600)
            .execute(store.db.pool())
            .await
            .unwrap();
            tokens.push(token);
        }
        sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 7")
            .execute(store.db.pool())
            .await
            .unwrap();
        sqlx::query("UPDATE users SET username = 'Alicia' WHERE id = ?")
            .bind(&actor.id)
            .execute(store.db.pool())
            .await
            .unwrap();
        store.close().await;

        let reopened = AuthStore::open(&path, &config).await.unwrap();
        let columns: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info('auth_sessions')")
                .fetch_all(reopened.db.pool())
                .await
                .unwrap();
        assert!(columns.iter().any(|name| name == "id"));
        assert!(!columns.iter().any(|name| name == "username"));
        let index: Option<String> = sqlx::query_scalar(
            "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_auth_sessions_user'",
        )
        .fetch_optional(reopened.db.pool())
        .await
        .unwrap();
        assert_eq!(index.as_deref(), Some("idx_auth_sessions_user"));

        let mut ids = Vec::new();
        for token in &tokens {
            let credential = reopened
                .resolve_credential(&session_credential(token))
                .await
                .unwrap()
                .unwrap();
            match credential {
                ApiCredential::Session(session) => {
                    assert_eq!(session.principal.actor().name, "Alicia");
                    ids.push(session.id);
                }
                ApiCredential::MachineToken(_) => {
                    panic!("preserved session token resolved as a machine token")
                }
            }
        }
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1]);
        assert!(ids.iter().all(|id| id.as_str().len() == TOKEN_BYTES * 2));
        let listed = reopened.list_sessions("Alicia").await.unwrap();
        assert_eq!(listed.len(), 2);
        reopened.close().await;
    }

    #[tokio::test]
    async fn reset_replaces_the_password_and_revokes_all_sessions() {
        let store = store().await;
        let actor = store.create_user("Bob", "first password").await.unwrap();
        let token = store.create_session(&actor).await.unwrap().token;

        store
            .reset_password("bob", "second password")
            .await
            .unwrap();
        assert!(
            store
                .resolve_credential(&session_credential(&token))
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            store
                .authenticate(attempt("Bob", "first password"))
                .await
                .unwrap(),
            AuthOutcome::Rejected
        );
        assert_eq!(
            store
                .authenticate(attempt("Bob", "second password"))
                .await
                .unwrap(),
            AuthOutcome::Authenticated(actor)
        );

        let error = store
            .reset_password("missing", "another password")
            .await
            .unwrap_err();
        assert_eq!(error.kind(), xboct_log_core::AppErrorKind::NotFound);
        store.close().await;
    }

    #[tokio::test]
    async fn expires_sessions() {
        let store = AuthStore::open(
            scratch_dir("auth-expired").join("auth.db"),
            &test_config(-1),
        )
        .await
        .unwrap();
        let actor = store
            .create_user("Eve", "long enough password")
            .await
            .unwrap();
        let token = store.create_session(&actor).await.unwrap().token;
        assert!(
            store
                .resolve_credential(&session_credential(&token))
                .await
                .unwrap()
                .is_none()
        );
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM auth_sessions")
            .fetch_one(store.db.pool())
            .await
            .unwrap();
        assert_eq!(count, 0);
        store.close().await;
    }

    #[tokio::test]
    async fn throttles_a_user_and_clears_attempts_on_reset() {
        let mut config = test_config(3600);
        config.login_max_per_user = 2;
        let store = AuthStore::open(scratch_dir("auth-limits").join("auth.db"), &config)
            .await
            .unwrap();
        let actor = store
            .create_user("carol", "long enough password")
            .await
            .unwrap();

        assert_eq!(
            store
                .authenticate(attempt("carol", "wrong password"))
                .await
                .unwrap(),
            AuthOutcome::Rejected
        );
        assert_eq!(
            store
                .authenticate(attempt("CAROL", "wrong password"))
                .await
                .unwrap(),
            AuthOutcome::Rejected
        );
        assert!(matches!(
            store
                .authenticate(attempt(" carol ", "long enough password"))
                .await
                .unwrap(),
            AuthOutcome::Throttled { retry_after_secs } if retry_after_secs >= 1
        ));

        store.clear_login_attempts("carol").await.unwrap();
        assert_eq!(
            store
                .authenticate(attempt("carol", "long enough password"))
                .await
                .unwrap(),
            AuthOutcome::Authenticated(actor)
        );
        store.close().await;
    }

    #[tokio::test]
    async fn throttles_a_source_even_when_usernames_differ() {
        let mut config = test_config(3600);
        config.login_max_per_source = 2;
        let store = AuthStore::open(scratch_dir("auth-source-limits").join("auth.db"), &config)
            .await
            .unwrap();
        store
            .create_user("dave", "long enough password")
            .await
            .unwrap();
        let mut from_source = attempt("dave", "wrong password");
        from_source.source = "192.0.2.10".parse().unwrap();

        assert_eq!(
            store.authenticate(from_source.clone()).await.unwrap(),
            AuthOutcome::Rejected
        );
        from_source.username = "other".to_owned();
        assert_eq!(
            store.authenticate(from_source.clone()).await.unwrap(),
            AuthOutcome::Rejected
        );
        assert!(matches!(
            store.authenticate(from_source).await.unwrap(),
            AuthOutcome::Throttled { .. }
        ));

        let mut from_other = attempt("dave", "wrong password");
        from_other.source = "192.0.2.11".parse().unwrap();
        assert_eq!(
            store.authenticate(from_other).await.unwrap(),
            AuthOutcome::Rejected
        );
        store.close().await;
    }

    #[tokio::test]
    async fn duplicate_username_is_reported_as_a_conflict() {
        let store = store().await;
        store
            .create_user("alice", "correct horse battery")
            .await
            .unwrap();
        let error = store
            .create_user("ALICE", "correct horse battery")
            .await
            .unwrap_err();
        assert_eq!(error.kind(), xboct_log_core::AppErrorKind::Conflict);
        assert_eq!(error.message(), "user already exists: ALICE");
        store.close().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_first_users_elect_one_admin() {
        let store = Arc::new(store().await);
        let first = {
            let store = store.clone();
            tokio::spawn(async move { store.create_user("alice", "correct horse battery").await })
        };
        let second = {
            let store = store.clone();
            tokio::spawn(async move { store.create_user("bob", "correct horse battery").await })
        };
        first.await.unwrap().unwrap();
        second.await.unwrap().unwrap();
        let roles: Vec<(String, String)> =
            sqlx::query_as("SELECT username, role FROM users ORDER BY username")
                .fetch_all(store.db.pool())
                .await
                .unwrap();
        assert_eq!(roles.len(), 2);
        assert_eq!(
            roles.iter().filter(|(_, role)| role == "admin").count(),
            1,
            "{roles:?}"
        );
        assert_eq!(
            roles.iter().filter(|(_, role)| role == "member").count(),
            1,
            "{roles:?}"
        );
        store.close().await;
    }

    #[tokio::test]
    async fn password_verification_keeps_the_async_runtime_responsive() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        use argon2::{Algorithm, Params, PasswordHasher as _, Version};

        let store = store().await;
        store
            .create_user("alice", "correct horse battery")
            .await
            .unwrap();
        let expensive = Argon2::new(
            Algorithm::Argon2id,
            Version::V0x13,
            Params::new(65_536, 3, 1, None).unwrap(),
        )
        .hash_password(b"correct horse battery")
        .unwrap()
        .to_string();
        sqlx::query("UPDATE users SET password_hash = ? WHERE username = 'alice'")
            .bind(expensive)
            .execute(store.db.pool())
            .await
            .unwrap();

        let ticks = Arc::new(AtomicUsize::new(0));
        let ticker_ticks = ticks.clone();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let ticker = tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(20));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            interval.tick().await;
            let _ = ready_tx.send(());
            loop {
                interval.tick().await;
                ticker_ticks.fetch_add(1, Ordering::SeqCst);
            }
        });
        ready_rx.await.unwrap();

        let outcome = store
            .authenticate(attempt("alice", "correct horse battery"))
            .await
            .unwrap();
        let observed = ticks.load(Ordering::SeqCst);
        ticker.abort();
        assert!(matches!(outcome, AuthOutcome::Authenticated(_)));
        assert!(
            observed > 0,
            "the runtime must run other tasks while Argon2 verifies a password"
        );
        store.close().await;
    }

    #[tokio::test]
    async fn changes_made_by_another_store_are_visible_immediately() {
        let dir = scratch_dir("auth-two-stores");
        let path = dir.join("auth.db");
        let config = test_config(3600);
        let primary = AuthStore::open(&path, &config).await.unwrap();
        let external = AuthStore::open(&path, &config).await.unwrap();
        assert_eq!(primary.mode().await.unwrap(), AuthMode::Local);

        let actor = external
            .create_user("alice", "correct horse battery")
            .await
            .unwrap();
        assert_eq!(primary.mode().await.unwrap(), AuthMode::Required);
        let token = external.create_session(&actor).await.unwrap().token;
        let credential = primary
            .resolve_credential(&session_credential(&token))
            .await
            .unwrap()
            .expect("the session is visible");
        assert!(credential.principal().projects().is_empty());

        external
            .put_project_grant("alice", "PROJ", ProjectRole::Write)
            .await
            .unwrap();
        let credential = primary
            .resolve_credential(&session_credential(&token))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            credential
                .principal()
                .projects()
                .get(&ProjectId::new("proj")),
            Some(&ProjectRole::Write)
        );

        external
            .remove_project_grant("alice", "PROJ")
            .await
            .unwrap();
        let credential = primary
            .resolve_credential(&session_credential(&token))
            .await
            .unwrap()
            .unwrap();
        assert!(credential.principal().projects().is_empty());

        external
            .reset_password("alice", "another correct horse")
            .await
            .unwrap();
        assert!(
            primary
                .resolve_credential(&session_credential(&token))
                .await
                .unwrap()
                .is_none()
        );

        primary.close().await;
        external.close().await;
    }

    #[tokio::test]
    async fn machine_tokens_are_hashed_named_listed_and_revoked() {
        let store = store().await;
        let actor = store
            .create_user("alice", "correct horse battery")
            .await
            .unwrap();
        let issued = store
            .create_user_token("ALICE", "  CI agent  ")
            .await
            .unwrap();
        assert!(issued.token.starts_with("xbl_pat_"), "{}", issued.token);
        assert_eq!(issued.name, "CI agent");
        assert_eq!(
            store.list_user_tokens("alice").await.unwrap(),
            vec![UserToken {
                id: issued.id.clone(),
                name: "CI agent".to_owned(),
                created_at: issued.created_at,
            }]
        );

        let stored: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM user_tokens")
            .fetch_all(store.db.pool())
            .await
            .unwrap();
        assert_eq!(stored.len(), 1);
        assert!(!stored[0].contains(&issued.token));
        let resolved = store
            .resolve_credential(&machine_credential(&issued.token))
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(resolved, ApiCredential::MachineToken(_)));
        assert_eq!(resolved.principal().actor(), &actor);

        let conflict = store
            .create_user_token("alice", "CI agent")
            .await
            .unwrap_err();
        assert_eq!(conflict.kind(), xboct_log_core::AppErrorKind::Conflict);

        let second = store.create_user_token("alice", "laptop").await.unwrap();
        assert_eq!(store.list_user_tokens("alice").await.unwrap().len(), 2);
        store.revoke_user_token(&second.id).await.unwrap();
        assert!(
            store
                .resolve_credential(&machine_credential(&second.token))
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .resolve_credential(&machine_credential(&issued.token))
                .await
                .unwrap()
                .is_some()
        );
        let error = store.revoke_user_token(&second.id).await.unwrap_err();
        assert_eq!(error.kind(), xboct_log_core::AppErrorKind::NotFound);
        let error = store.create_user_token("missing", "CI").await.unwrap_err();
        assert_eq!(error.kind(), xboct_log_core::AppErrorKind::NotFound);
        store.close().await;
    }

    #[tokio::test]
    async fn reset_password_revokes_machine_tokens_and_sessions() {
        let store = store().await;
        let actor = store
            .create_user("bob", "correct horse battery")
            .await
            .unwrap();
        let issued = store.create_user_token("bob", "agent").await.unwrap();
        let session = store.create_session(&actor).await.unwrap().token;

        store
            .reset_password("bob", "another correct horse")
            .await
            .unwrap();

        assert!(
            store
                .resolve_credential(&session_credential(&session))
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .resolve_credential(&machine_credential(&issued.token))
                .await
                .unwrap()
                .is_none()
        );
        assert!(store.list_user_tokens("bob").await.unwrap().is_empty());
        store.close().await;
    }

    #[tokio::test]
    async fn machine_token_rights_follow_current_project_grants() {
        let store = store().await;
        store
            .create_user("carol", "correct horse battery")
            .await
            .unwrap();
        let issued = store.create_user_token("carol", "agent").await.unwrap();
        let credential = machine_credential(&issued.token);

        store
            .put_project_grant("carol", "PROJ", ProjectRole::Read)
            .await
            .unwrap();
        let credential_value = store
            .resolve_credential(&credential)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            credential_value
                .principal()
                .projects()
                .get(&ProjectId::new("proj")),
            Some(&ProjectRole::Read)
        );

        store
            .put_project_grant("carol", "PROJ", ProjectRole::Write)
            .await
            .unwrap();
        let credential_value = store
            .resolve_credential(&credential)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            credential_value
                .principal()
                .projects()
                .get(&ProjectId::new("proj")),
            Some(&ProjectRole::Write)
        );

        store.remove_project_grant("carol", "PROJ").await.unwrap();
        let credential_value = store
            .resolve_credential(&credential)
            .await
            .unwrap()
            .unwrap();
        assert!(credential_value.principal().projects().is_empty());
        store.close().await;
    }
}
