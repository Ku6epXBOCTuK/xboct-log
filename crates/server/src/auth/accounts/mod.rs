use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use serde::Serialize;
use sqlx::SqliteConnection;
use xboct_log_core::{
    Actor, AppError, DataDir, Db, InstanceRole, MissingEntity, OpsError, ProjectId, ProjectRole,
    Result, SqliteWriteResult, UnexpectedError, UserId, project_exists,
};

use super::repository::{clear_login_attempts, delete_session, revoke_in};
use super::store::AuthService;
use super::{
    AuthenticatedSession, Password, RevocationPlan, SessionId, SessionSummary, Username,
    hex_digest, now_secs, random_hex, validate_password,
};
use crate::oauth::ConnectedApp;

const MACHINE_TOKEN_PREFIX: &str = "xbl_pat_";
const TOKEN_NAME_MAX_LENGTH: usize = 128;
const TOKEN_BYTES: usize = 32;

struct GrantRef<'a> {
    username: &'a Username,
    project_id: &'a ProjectId,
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

#[derive(Clone, PartialEq, Eq)]
pub struct TokenSecret(String);

impl TokenSecret {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for TokenSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("TokenSecret([redacted])")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UserProjectGrant {
    pub project_id: ProjectId,
    pub role: ProjectRole,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UserAccount {
    pub username: String,
    pub role: InstanceRole,
    pub projects: Vec<UserProjectGrant>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UserToken {
    pub id: String,
    pub name: String,
    pub created_at: i64,
}

#[derive(Debug)]
pub struct IssuedUserToken {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub token: TokenSecret,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccountDetails {
    pub username: String,
    pub role: InstanceRole,
    pub projects: Vec<UserProjectGrant>,
    pub sessions: Vec<SessionSummary>,
    pub tokens: Vec<UserToken>,
    pub apps: Vec<ConnectedApp>,
}

#[async_trait]
pub trait ProjectCatalog: Send + Sync {
    async fn contains(&self, project_id: &ProjectId) -> Result<bool>;
}

pub struct DatabaseProjects {
    db: Arc<Db>,
}

impl DatabaseProjects {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db }
    }
}

#[async_trait]
impl ProjectCatalog for DatabaseProjects {
    async fn contains(&self, project_id: &ProjectId) -> Result<bool> {
        project_exists(self.db.as_ref(), project_id.as_str()).await
    }
}

pub struct ExistingDatabaseProjects {
    path: PathBuf,
}

impl ExistingDatabaseProjects {
    pub fn new(data: &DataDir) -> Self {
        Self { path: data.db() }
    }
}

#[async_trait]
impl ProjectCatalog for ExistingDatabaseProjects {
    async fn contains(&self, project_id: &ProjectId) -> Result<bool> {
        if !self.path.is_file() {
            return Ok(false);
        }
        let db = Db::open(&self.path).await?;
        let exists = project_exists(&db, project_id.as_str()).await;
        db.close().await;
        exists
    }
}

mod sealed {
    pub trait Sealed {}
}

pub trait AdminAuthority: sealed::Sealed {}

#[derive(Clone, Copy)]
pub struct OfflineAuthority(());

impl OfflineAuthority {
    pub(super) fn new() -> Self {
        Self(())
    }
}

impl sealed::Sealed for OfflineAuthority {}
impl AdminAuthority for OfflineAuthority {}
impl sealed::Sealed for crate::auth::AdminSession {}
impl AdminAuthority for crate::auth::AdminSession {}

#[cfg(test)]
pub(crate) fn test_authority() -> OfflineAuthority {
    OfflineAuthority::new()
}

#[derive(Clone)]
pub struct AccountService {
    auth: Arc<AuthService>,
    projects: Arc<dyn ProjectCatalog>,
    password_min_length: usize,
}

impl AccountService {
    pub(super) fn new(
        auth: Arc<AuthService>,
        projects: Arc<dyn ProjectCatalog>,
        password_min_length: usize,
    ) -> Self {
        Self {
            auth,
            projects,
            password_min_length,
        }
    }

    pub async fn list_accounts<A: AdminAuthority>(&self, _: &A) -> Result<Vec<UserAccount>> {
        let users: Vec<(UserId, String, String)> =
            sqlx::query_as("SELECT id, username, role FROM users ORDER BY username COLLATE NOCASE")
                .fetch_all(self.auth.repo().db.pool())
                .await?;
        let mut accounts = Vec::with_capacity(users.len());
        for (id, username, role) in users {
            let grants = self.project_grants(&id).await?;
            accounts.push(UserAccount {
                username,
                role: InstanceRole::try_from(role.as_str()).map_err(|value| {
                    AppError::from(UnexpectedError::StoredRole { detail: value })
                })?,
                projects: grants,
            });
        }
        Ok(accounts)
    }

    pub async fn account<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
    ) -> Result<AccountDetails> {
        let row: Option<(UserId, String, String)> = sqlx::query_as(
            "SELECT id, username, role FROM users WHERE username = ? COLLATE NOCASE",
        )
        .bind(username.as_str())
        .fetch_optional(self.auth.repo().db.pool())
        .await?;
        let Some((id, username, role)) = row else {
            return Err(AppError::missing(username));
        };
        let projects = self.project_grants(&id).await?;
        let sessions = self.sessions_for(&id).await?;
        let tokens = self.tokens_for(&id).await?;
        let apps = crate::oauth::store::list_connected_apps(&self.auth, &id).await?;
        Ok(AccountDetails {
            username,
            role: InstanceRole::try_from(role.as_str())
                .map_err(|value| AppError::from(UnexpectedError::StoredRole { detail: value }))?,
            projects,
            sessions,
            tokens,
            apps,
        })
    }

    async fn project_grants(&self, user_id: &UserId) -> Result<Vec<UserProjectGrant>> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT project_id, role FROM project_grants WHERE user_id = ? ORDER BY project_id COLLATE NOCASE",
        )
        .bind(user_id)
        .fetch_all(self.auth.repo().db.pool())
        .await?;
        rows.into_iter()
            .map(|(project_id, role)| {
                Ok(UserProjectGrant {
                    project_id: ProjectId::new(project_id),
                    role: ProjectRole::try_from(role.as_str()).map_err(|value| {
                        AppError::from(UnexpectedError::StoredRole { detail: value })
                    })?,
                })
            })
            .collect()
    }

    async fn sessions_for(&self, user_id: &UserId) -> Result<Vec<SessionSummary>> {
        let rows: Vec<(String, i64, i64)> = sqlx::query_as(
            "SELECT id, created_at, expires_at FROM auth_sessions
             WHERE user_id = ? AND expires_at > ?
             ORDER BY created_at DESC, id",
        )
        .bind(user_id)
        .bind(now_secs())
        .fetch_all(self.auth.repo().db.pool())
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

    async fn tokens_for(&self, user_id: &UserId) -> Result<Vec<UserToken>> {
        let rows: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT id, name, created_at FROM user_tokens
             WHERE user_id = ? ORDER BY name COLLATE NOCASE, id",
        )
        .bind(user_id)
        .fetch_all(self.auth.repo().db.pool())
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

    pub async fn create_user<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
        password: Password,
        role: InstanceRole,
    ) -> Result<Actor> {
        validate_password(&password, self.password_min_length)?;
        let hash = self.auth.repo().passwords.hash(password).await?;
        let id = UserId::generate()?;
        let mut tx = self.auth.repo().db.begin().await?;
        sqlx::query(
            "INSERT INTO users (id, username, password_hash, role, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(username.as_str())
        .bind(hash)
        .bind(role.as_str())
        .bind(now_secs())
        .execute(&mut *tx)
        .await
        .conflict_with(xboct_log_core::AuthError::UserAlreadyExists {
            username: username.to_string(),
        })?;
        tx.commit().await?;
        Ok(Actor::new(id, username.to_string()))
    }

    pub async fn set_instance_role<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
        role: InstanceRole,
    ) -> Result<()> {
        let updated = sqlx::query(
            "UPDATE users SET role = ?
             WHERE username = ? COLLATE NOCASE
               AND (? = 'admin' OR role <> 'admin'
                    OR (SELECT COUNT(*) FROM users WHERE role = 'admin') > 1)",
        )
        .bind(role.as_str())
        .bind(username.as_str())
        .bind(role.as_str())
        .execute(self.auth.repo().db.pool())
        .await?;
        if updated.rows_affected() > 0 {
            return Ok(());
        }
        let current: Option<String> =
            sqlx::query_scalar("SELECT role FROM users WHERE username = ? COLLATE NOCASE")
                .bind(username.as_str())
                .fetch_optional(self.auth.repo().db.pool())
                .await?;
        match current {
            None => Err(AppError::missing(username)),
            Some(_) => Err(xboct_log_core::AuthError::CannotDemoteLastAdministrator.into()),
        }
    }

    pub async fn grant_project_role<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
        project_id: &ProjectId,
        role: ProjectRole,
    ) -> Result<()> {
        let project_id = ProjectId::new(project_id.as_str().trim());
        if project_id.as_str().is_empty() {
            return Err(OpsError::ProjectIdEmpty.into());
        }
        if !self.projects.contains(&project_id).await? {
            return Err(AppError::missing(&project_id));
        }
        self.put_project_grant(username, &project_id, role).await
    }

    async fn put_project_grant(
        &self,
        username: &Username,
        project_id: &ProjectId,
        role: ProjectRole,
    ) -> Result<()> {
        let user_id = self.user_id(username).await?;
        sqlx::query(
            "INSERT INTO project_grants (user_id, project_id, role) VALUES (?, ?, ?)
             ON CONFLICT(user_id, project_id) DO UPDATE SET role = excluded.role",
        )
        .bind(&user_id)
        .bind(project_id.as_str())
        .bind(role.as_str())
        .execute(self.auth.repo().db.pool())
        .await?;
        Ok(())
    }

    pub async fn remove_project_grant<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
        project_id: &ProjectId,
    ) -> Result<()> {
        let project_id = ProjectId::new(project_id.as_str().trim());
        let result = sqlx::query(
            "DELETE FROM project_grants WHERE user_id = (SELECT id FROM users WHERE username = ? COLLATE NOCASE) AND project_id = ? COLLATE NOCASE",
        )
        .bind(username.as_str())
        .bind(project_id.as_str())
        .execute(self.auth.repo().db.pool())
        .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::missing(&GrantRef {
                username,
                project_id: &project_id,
            }));
        }
        Ok(())
    }

    pub async fn create_user_token<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
        name: &str,
    ) -> Result<IssuedUserToken> {
        let name = validate_token_name(name)?;
        let user_id = self.user_id(username).await?;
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
        .execute(self.auth.repo().db.pool())
        .await
        .conflict_with(xboct_log_core::AuthError::TokenNameAlreadyExists {
            name: name.to_string(),
        })?;
        Ok(IssuedUserToken {
            id,
            name,
            created_at,
            token: TokenSecret(token),
        })
    }

    pub async fn list_user_tokens<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
    ) -> Result<Vec<UserToken>> {
        let user_id = self.user_id(username).await?;
        self.tokens_for(&user_id).await
    }

    pub async fn revoke_user_token<A: AdminAuthority>(&self, _: &A, token_id: &str) -> Result<()> {
        let token_id = token_id.trim();
        let result = sqlx::query("DELETE FROM user_tokens WHERE id = ?")
            .bind(token_id)
            .execute(self.auth.repo().db.pool())
            .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::missing(&TokenRef(token_id)));
        }
        Ok(())
    }

    pub async fn reset_password<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
        password: Password,
    ) -> Result<()> {
        validate_password(&password, self.password_min_length)?;
        let hash = self.auth.repo().passwords.hash(password).await?;
        let now = now_secs();
        let mut tx = self.auth.repo().db.begin().await?;
        let user_id = user_id_in(&mut tx, username).await?;
        sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
            .bind(hash)
            .bind(&user_id)
            .execute(&mut *tx)
            .await?;
        revoke_in(&mut tx, &user_id, RevocationPlan::Everything, now).await?;
        clear_login_attempts(&mut tx, username.as_str()).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn change_own_password(
        &self,
        session: &AuthenticatedSession,
        current_password: Password,
        new_password: Password,
    ) -> Result<()> {
        let actor = session.principal().actor();
        let row: Option<(String, String)> =
            sqlx::query_as("SELECT username, password_hash FROM users WHERE id = ?")
                .bind(&actor.id)
                .fetch_optional(self.auth.repo().db.pool())
                .await?;
        let Some((username, current_hash)) = row else {
            return Err(AppError::missing(&actor.id));
        };
        if !self
            .auth
            .repo()
            .passwords
            .verify(current_password, current_hash.clone())
            .await?
        {
            return Err(xboct_log_core::AuthError::CurrentPasswordIncorrect.into());
        }
        validate_password(&new_password, self.password_min_length)?;
        let new_hash = self.auth.repo().passwords.hash(new_password).await?;
        let now = now_secs();
        let mut tx = self.auth.repo().db.begin().await?;
        let active: Option<(UserId, i64)> =
            sqlx::query_as("SELECT user_id, expires_at FROM auth_sessions WHERE id = ?")
                .bind(session.id().as_str())
                .fetch_optional(&mut *tx)
                .await?;
        match active {
            Some((user_id, expires_at)) if user_id == actor.id && expires_at > now => {}
            _ => {
                return Err(xboct_log_core::AuthError::CurrentSessionInactive.into());
            }
        }
        let stored_hash: Option<String> =
            sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?")
                .bind(&actor.id)
                .fetch_optional(&mut *tx)
                .await?;
        if stored_hash.as_deref() != Some(current_hash.as_str()) {
            return Err(xboct_log_core::AuthError::PasswordChangedConcurrently.into());
        }
        sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
            .bind(new_hash)
            .bind(&actor.id)
            .execute(&mut *tx)
            .await?;
        revoke_in(
            &mut tx,
            &actor.id,
            RevocationPlan::ExceptSession(session.id().clone()),
            now,
        )
        .await?;
        clear_login_attempts(&mut tx, &username).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn revoke_credentials<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
    ) -> Result<()> {
        self.revoke_for(username, RevocationPlan::Everything).await
    }

    pub async fn revoke_sessions<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
    ) -> Result<()> {
        self.revoke_for(username, RevocationPlan::Sessions).await
    }

    pub async fn revoke_tokens_and_oauth<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
    ) -> Result<()> {
        self.revoke_for(username, RevocationPlan::TokensAndOauth)
            .await
    }

    async fn revoke_for(&self, username: &Username, plan: RevocationPlan) -> Result<()> {
        let now = now_secs();
        let mut tx = self.auth.repo().db.begin().await?;
        let user_id = user_id_in(&mut tx, username).await?;
        revoke_in(&mut tx, &user_id, plan, now).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn list_sessions<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
    ) -> Result<Vec<SessionSummary>> {
        let user_id = self.user_id(username).await?;
        self.sessions_for(&user_id).await
    }

    pub async fn revoke_session<A: AdminAuthority>(&self, _: &A, id: &SessionId) -> Result<()> {
        if !delete_session(&self.auth.repo().db, id).await? {
            return Err(AppError::missing(id));
        }
        Ok(())
    }

    pub async fn list_connected_apps<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
    ) -> Result<Vec<ConnectedApp>> {
        let user_id = self.user_id(username).await?;
        crate::oauth::store::list_connected_apps(&self.auth, &user_id).await
    }

    pub async fn revoke_connected_app<A: AdminAuthority>(
        &self,
        _: &A,
        username: &Username,
        client_id: &str,
    ) -> Result<()> {
        let user_id = self.user_id(username).await?;
        crate::oauth::store::revoke_user_app_by_id(&self.auth, &user_id, client_id).await
    }

    async fn user_id(&self, username: &Username) -> Result<UserId> {
        let user_id: Option<UserId> =
            sqlx::query_scalar("SELECT id FROM users WHERE username = ? COLLATE NOCASE")
                .bind(username.as_str())
                .fetch_optional(self.auth.repo().db.pool())
                .await?;
        user_id.ok_or_else(|| AppError::missing(username))
    }
}

async fn user_id_in(conn: &mut SqliteConnection, username: &Username) -> Result<UserId> {
    let user_id: Option<UserId> =
        sqlx::query_scalar("SELECT id FROM users WHERE username = ? COLLATE NOCASE")
            .bind(username.as_str())
            .fetch_optional(&mut *conn)
            .await?;
    user_id.ok_or_else(|| AppError::missing(username))
}

fn validate_token_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > TOKEN_NAME_MAX_LENGTH {
        return Err(xboct_log_core::AuthError::TokenNameLength {
            max: TOKEN_NAME_MAX_LENGTH,
        }
        .into());
    }
    if name.chars().any(|character| character.is_control()) {
        return Err(xboct_log_core::AuthError::TokenNameControl.into());
    }
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests;
