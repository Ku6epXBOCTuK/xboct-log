use std::sync::Arc;

use xboct_log_core::{
    Actor, AppError, AuthError, InstanceRole, Principal, ProjectId, ProjectRole, Result, UserId,
};

use super::repository::{AuthRepository, delete_session};
use super::transport::Credential;
use super::{
    AuthMode, AuthOutcome, IssuedSession, LoginAttempt, SessionId, SessionSummary, TOKEN_BYTES,
    hex_digest, now_secs, random_hex,
};

#[derive(Clone)]
pub struct AuthenticatedSession {
    id: SessionId,
    principal: Principal,
}

impl AuthenticatedSession {
    pub fn id(&self) -> &SessionId {
        &self.id
    }

    pub fn principal(&self) -> &Principal {
        &self.principal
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

#[derive(Debug, Clone, Copy)]
struct AttemptWindow {
    failures: i64,
    started_at: i64,
}

pub struct AuthService {
    repo: Arc<AuthRepository>,
}

impl AuthService {
    pub(super) fn new(repo: Arc<AuthRepository>) -> Self {
        Self { repo }
    }

    pub(super) fn repo(&self) -> &AuthRepository {
        &self.repo
    }

    pub async fn close(&self) {
        self.repo.close().await;
    }

    pub async fn mode(&self) -> Result<AuthMode> {
        let has_users: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users)")
            .fetch_one(self.repo.db.pool())
            .await?;
        Ok(AuthMode::from_has_users(has_users != 0))
    }

    pub async fn admin_count(&self) -> Result<i64> {
        sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE role = 'admin'")
            .fetch_one(self.repo.db.pool())
            .await
            .map_err(Into::into)
    }

    pub(super) async fn principal_for_actor(&self, actor: Actor) -> Result<Principal> {
        let role: Option<String> = sqlx::query_scalar("SELECT role FROM users WHERE id = ?")
            .bind(&actor.id)
            .fetch_optional(self.repo.db.pool())
            .await?;
        let Some(role) = role else {
            return Err(AuthError::UserNotFound {
                id: actor.id.to_string(),
            }
            .into());
        };
        let grants: Vec<(String, String)> =
            sqlx::query_as("SELECT project_id, role FROM project_grants WHERE user_id = ?")
                .bind(&actor.id)
                .fetch_all(self.repo.db.pool())
                .await?;
        let projects = grants
            .into_iter()
            .map(|(project_id, role)| {
                Ok((
                    ProjectId::new(project_id),
                    ProjectRole::try_from(role.as_str()).map_err(|value| {
                        AppError::from(xboct_log_core::UnexpectedError::StoredRole {
                            detail: value,
                        })
                    })?,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Principal::new(
            actor,
            InstanceRole::try_from(role.as_str()).map_err(|value| {
                AppError::from(xboct_log_core::UnexpectedError::StoredRole { detail: value })
            })?,
            projects,
        ))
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
                    super::oauth::resolve_access_token(self, token, resource).await?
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
            delete_session(&self.repo.db, &id).await?;
            return Ok(None);
        }
        let Some(principal) = self.principal_if_present(actor).await? else {
            return Ok(None);
        };
        Ok(Some(AuthenticatedSession { id, principal }))
    }

    async fn resolve_machine_token(&self, token: &str) -> Result<Option<Principal>> {
        let token_hash = hex_digest(token.as_bytes());
        let row: Option<(UserId, String)> = sqlx::query_as(
            "SELECT users.id, users.username
             FROM user_tokens JOIN users ON users.id = user_tokens.user_id
             WHERE user_tokens.token_hash = ?",
        )
        .bind(&token_hash)
        .fetch_optional(self.repo.db.pool())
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

        let row: Option<(UserId, String, String)> = sqlx::query_as(
            "SELECT id, username, password_hash FROM users WHERE username = ? COLLATE NOCASE",
        )
        .bind(&username)
        .fetch_optional(self.repo.db.pool())
        .await?;
        let Some((id, name, hash)) = row else {
            self.repo
                .passwords
                .verify(attempt.password, self.repo.dummy_hash.clone())
                .await?;
            return Ok(AuthOutcome::Rejected);
        };
        if !self.repo.passwords.verify(attempt.password, hash).await? {
            return Ok(AuthOutcome::Rejected);
        }
        sqlx::query("DELETE FROM auth_login_user_attempts WHERE source = ? AND username = ?")
            .bind(&source)
            .bind(&username)
            .execute(self.repo.db.pool())
            .await?;
        Ok(AuthOutcome::Authenticated(Actor::new(id, name)))
    }

    async fn record_source_attempt(&self, source: &str, now: i64) -> Result<AttemptWindow> {
        let cutoff = now.saturating_sub(self.repo.login.window_secs);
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
        .fetch_one(self.repo.db.pool())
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
        let cutoff = now.saturating_sub(self.repo.login.window_secs);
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
        .fetch_one(self.repo.db.pool())
        .await?;
        Ok(AttemptWindow {
            failures,
            started_at,
        })
    }

    async fn prune_attempts(&self, now: i64) -> Result<()> {
        let cutoff = now.saturating_sub(self.repo.login.window_secs);
        sqlx::query("DELETE FROM auth_login_source_attempts WHERE window_started_at < ?")
            .bind(cutoff)
            .execute(self.repo.db.pool())
            .await?;
        sqlx::query("DELETE FROM auth_login_user_attempts WHERE window_started_at < ?")
            .bind(cutoff)
            .execute(self.repo.db.pool())
            .await?;
        Ok(())
    }

    fn throttled_for(&self, source: &AttemptWindow, user: &AttemptWindow, now: i64) -> Option<i64> {
        let source_over = source.failures > self.repo.login.max_per_source;
        let user_over = user.failures > self.repo.login.max_per_user;
        if !source_over && !user_over {
            return None;
        }
        let started_at = if source_over {
            source.started_at
        } else {
            user.started_at
        };
        Some((started_at + self.repo.login.window_secs - now).max(1))
    }

    pub(crate) async fn create_session(&self, actor: &Actor) -> Result<IssuedSession> {
        let id = SessionId::generate()?;
        let token = random_hex(TOKEN_BYTES)?;
        let token_hash = hex_digest(token.as_bytes());
        let now = now_secs();
        let expires_at = now + self.repo.ttl_secs;
        sqlx::query(
            "INSERT INTO auth_sessions (id, token_hash, user_id, created_at, expires_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id.as_str())
        .bind(token_hash)
        .bind(&actor.id)
        .bind(now)
        .bind(expires_at)
        .execute(self.repo.db.pool())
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

    pub(crate) async fn revoke_credential_session(&self, credential: &Credential) -> Result<()> {
        if let Some(ApiCredential::Session(session)) = self.resolve_credential(credential).await? {
            delete_session(&self.repo.db, session.id()).await?;
        }
        Ok(())
    }

    async fn session_from_db(&self, token_hash: &str) -> Result<Option<(SessionId, Actor, i64)>> {
        let row: Option<(String, UserId, String, i64)> = sqlx::query_as(
            "SELECT sessions.id, users.id, users.username, sessions.expires_at
             FROM auth_sessions sessions
             JOIN users ON users.id = sessions.user_id
             WHERE sessions.token_hash = ?",
        )
        .bind(token_hash)
        .fetch_optional(self.repo.db.pool())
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
