use std::{fmt, net::IpAddr, path::Path, sync::Arc};

use argon2::{Argon2, PasswordHash, PasswordHasher as _, PasswordVerifier};
use chrono::Utc;
use schemars::JsonSchema;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use xboct_log_core::{
    Access, ActivitySource, Actor, AppError, Config, Db, InstanceRole, MissingEntity, Principal,
    ProjectId, ProjectRole, RequestMeta, Result, SqliteWriteResult,
};

pub const TOKEN_HEADER: &str = "x-xboct-token";
pub const COOKIE_NAME: &str = "xboct_session";

const USERNAME_MAX_LENGTH: usize = 128;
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

// NOTE: unknown users verify this hash so their work matches a wrong password.
const DUMMY_PASSWORD: &str = "xboct-log dummy password";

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

#[derive(Debug, Clone)]
pub enum AuthContext {
    Local,
    Required { principal: Option<Principal> },
}

impl AuthContext {
    pub fn mode(&self) -> AuthMode {
        match self {
            Self::Local => AuthMode::Local,
            Self::Required { .. } => AuthMode::Required,
        }
    }

    pub fn principal(&self) -> Option<&Principal> {
        match self {
            Self::Local => None,
            Self::Required { principal } => principal.as_ref(),
        }
    }

    pub fn access(&self) -> Result<Access> {
        match self {
            Self::Local => Ok(Access::local()),
            Self::Required {
                principal: Some(principal),
            } => Ok(Access::user(principal.clone())),
            Self::Required { principal: None } => Err(AppError::unauthorized("sign in required")),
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

    pub async fn resolve_principal(&self, token: &str) -> Result<Option<Principal>> {
        let token_hash = hex_digest(token.as_bytes());
        let Some((actor, expires_at)) = self.session_from_db(&token_hash).await? else {
            return Ok(None);
        };
        if expires_at <= now_secs() {
            self.expire_session(&token_hash).await?;
            return Ok(None);
        }
        match self.principal_for_actor(actor).await {
            Ok(principal) => Ok(Some(principal)),
            Err(error) if error.kind() == xboct_log_core::AppErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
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

    pub async fn create_session(&self, actor: &Actor) -> Result<String> {
        let token = random_hex(TOKEN_BYTES)?;
        let token_hash = hex_digest(token.as_bytes());
        let now = now_secs();
        sqlx::query(
            "INSERT INTO auth_sessions (token_hash, user_id, username, created_at, expires_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(token_hash)
        .bind(&actor.id)
        .bind(&actor.name)
        .bind(now)
        .bind(now + self.ttl_secs)
        .execute(self.db.pool())
        .await?;
        Ok(token)
    }

    pub async fn revoke_token(&self, token: &str) -> Result<()> {
        let token_hash = hex_digest(token.as_bytes());
        sqlx::query("DELETE FROM auth_sessions WHERE token_hash = ?")
            .bind(&token_hash)
            .execute(self.db.pool())
            .await?;
        Ok(())
    }

    async fn session_from_db(&self, token_hash: &str) -> Result<Option<(Actor, i64)>> {
        let row: Option<(String, String, i64)> = sqlx::query_as(
            "SELECT user_id, username, expires_at FROM auth_sessions WHERE token_hash = ?",
        )
        .bind(token_hash)
        .fetch_optional(self.db.pool())
        .await?;
        Ok(row.map(|(id, name, expires_at)| (Actor::new(id, name), expires_at)))
    }

    async fn expire_session(&self, token_hash: &str) -> Result<()> {
        sqlx::query("DELETE FROM auth_sessions WHERE token_hash = ?")
            .bind(token_hash)
            .execute(self.db.pool())
            .await?;
        Ok(())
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
        let mut config = Config::from_lookup(|name| match name {
            "XBOCT_LOG_DB" => Some("auth-test.db".to_owned()),
            _ => None,
        })
        .unwrap();
        config.session_ttl_secs = ttl_secs;
        config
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

        let token = store.create_session(&actor).await.unwrap();
        assert_ne!(token, "correct horse battery");
        assert_eq!(
            store
                .resolve_principal(&token)
                .await
                .unwrap()
                .map(|principal| principal.actor().clone()),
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

        store.revoke_token(&token).await.unwrap();
        assert!(store.resolve_principal(&token).await.unwrap().is_none());
        store.close().await;
    }

    #[tokio::test]
    async fn reset_replaces_the_password_and_revokes_all_sessions() {
        let store = store().await;
        let actor = store.create_user("Bob", "first password").await.unwrap();
        let token = store.create_session(&actor).await.unwrap();

        store
            .reset_password("bob", "second password")
            .await
            .unwrap();
        assert!(store.resolve_principal(&token).await.unwrap().is_none());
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
        let token = store.create_session(&actor).await.unwrap();
        assert!(store.resolve_principal(&token).await.unwrap().is_none());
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
        let token = external.create_session(&actor).await.unwrap();
        let principal = primary
            .resolve_principal(&token)
            .await
            .unwrap()
            .expect("the session is visible");
        assert!(principal.projects().is_empty());

        external
            .put_project_grant("alice", "PROJ", ProjectRole::Write)
            .await
            .unwrap();
        let principal = primary.resolve_principal(&token).await.unwrap().unwrap();
        assert_eq!(
            principal.projects().get(&ProjectId::new("proj")),
            Some(&ProjectRole::Write)
        );

        external
            .remove_project_grant("alice", "PROJ")
            .await
            .unwrap();
        let principal = primary.resolve_principal(&token).await.unwrap().unwrap();
        assert!(principal.projects().is_empty());

        external
            .reset_password("alice", "another correct horse")
            .await
            .unwrap();
        assert!(primary.resolve_principal(&token).await.unwrap().is_none());

        primary.close().await;
        external.close().await;
    }
}
