use xboct_log_core::{AuthError, OpsError, UnexpectedError};
#[cfg(test)]
mod tests;

use std::{fmt, sync::Arc};

use serde::Serialize;
use sqlx::SqliteConnection;
use xboct_log_core::{
    Actor, AppError, Db, InstanceRole, MissingEntity, ProjectId, ProjectRole, Result,
    SqliteWriteResult, UserId, project_exists,
};

use crate::auth::{
    AuthStore, AuthenticatedSession, Password, SessionId, SessionSummary, hex_digest, now_secs,
    random_hex, validate_password,
};
use crate::oauth::ConnectedApp;
use crate::oauth::store::{list_connected_apps, revoke_all_for_user, revoke_user_app_by_id};

const MACHINE_TOKEN_PREFIX: &str = "xbl_pat_";
const USERNAME_MAX_LENGTH: usize = 128;
const TOKEN_NAME_MAX_LENGTH: usize = 128;
const TOKEN_BYTES: usize = 32;

struct UsernameRef<'a>(&'a str);

impl fmt::Display for UsernameRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl MissingEntity for UsernameRef<'_> {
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

enum RevocationPlan {
    Everything,
    ExceptSession(SessionId),
    Sessions,
    TokensAndOauth,
}

#[derive(Clone)]
pub struct AccountService {
    auth: Arc<AuthStore>,
}

impl AccountService {
    pub fn new(auth: Arc<AuthStore>) -> Self {
        Self { auth }
    }

    pub async fn list_accounts(&self) -> Result<Vec<UserAccount>> {
        let users: Vec<(UserId, String, String)> =
            sqlx::query_as("SELECT id, username, role FROM users ORDER BY username COLLATE NOCASE")
                .fetch_all(self.auth.db().pool())
                .await?;
        let mut accounts = Vec::with_capacity(users.len());
        for (id, username, role) in users {
            let grants = self.project_grants(self.auth.db().pool(), &id).await?;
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

    pub async fn account(&self, username: &str) -> Result<AccountDetails> {
        let row: Option<(UserId, String, String)> = sqlx::query_as(
            "SELECT id, username, role FROM users WHERE username = ? COLLATE NOCASE",
        )
        .bind(username.trim())
        .fetch_optional(self.auth.db().pool())
        .await?;
        let Some((id, username, role)) = row else {
            return Err(AppError::missing(&UsernameRef(username.trim())));
        };
        let projects = self.project_grants(self.auth.db().pool(), &id).await?;
        let sessions = self.sessions_for(&id).await?;
        let tokens = self.tokens_for(&id).await?;
        let apps = list_connected_apps(&self.auth, &id).await?;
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

    async fn project_grants<'e>(
        &self,
        executor: impl sqlx::Executor<'e, Database = sqlx::Sqlite>,
        user_id: &UserId,
    ) -> Result<Vec<UserProjectGrant>> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT project_id, role FROM project_grants WHERE user_id = ? ORDER BY project_id COLLATE NOCASE",
        )
        .bind(user_id)
        .fetch_all(executor)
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
        .fetch_all(self.auth.db().pool())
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
        .fetch_all(self.auth.db().pool())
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

    pub async fn create_user(
        &self,
        username: &str,
        password: Password,
        role: InstanceRole,
    ) -> Result<Actor> {
        let username = validate_username(username)?;
        validate_password(&password)?;
        let hash = self.auth.passwords().hash(password).await?;
        let id = UserId::generate()?;
        let mut tx = self.auth.db().begin().await?;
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
        .conflict_with(AuthError::UserAlreadyExists { username: username.to_string() })?;
        tx.commit().await?;
        Ok(Actor::new(id, username))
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
        .execute(self.auth.db().pool())
        .await?;
        if updated.rows_affected() > 0 {
            return Ok(());
        }
        let current: Option<String> =
            sqlx::query_scalar("SELECT role FROM users WHERE username = ? COLLATE NOCASE")
                .bind(username)
                .fetch_optional(self.auth.db().pool())
                .await?;
        match current {
            None => Err(AppError::missing(&UsernameRef(username))),
            Some(_) => Err(AuthError::CannotDemoteLastAdministrator.into()),
        }
    }

    pub async fn grant_project_role(
        &self,
        core_db: &Db,
        username: &str,
        project_id: &str,
        role: ProjectRole,
    ) -> Result<()> {
        let project_id = project_id.trim();
        if project_id.is_empty() {
            return Err(OpsError::ProjectIdEmpty.into());
        }
        if !project_exists(core_db, project_id).await? {
            return Err(AppError::missing(&ProjectId::new(project_id)));
        }
        self.put_project_grant(username, project_id, role).await
    }

    async fn put_project_grant(
        &self,
        username: &str,
        project_id: &str,
        role: ProjectRole,
    ) -> Result<()> {
        let user_id = self.user_id(username).await?;
        sqlx::query(
            "INSERT INTO project_grants (user_id, project_id, role) VALUES (?, ?, ?)
             ON CONFLICT(user_id, project_id) DO UPDATE SET role = excluded.role",
        )
        .bind(&user_id)
        .bind(project_id)
        .bind(role.as_str())
        .execute(self.auth.db().pool())
        .await?;
        Ok(())
    }

    pub async fn remove_project_grant(&self, username: &str, project_id: &str) -> Result<()> {
        let result = sqlx::query(
            "DELETE FROM project_grants WHERE user_id = (SELECT id FROM users WHERE username = ? COLLATE NOCASE) AND project_id = ? COLLATE NOCASE",
        )
        .bind(username.trim())
        .bind(project_id.trim())
        .execute(self.auth.db().pool())
        .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::missing(&GrantRef {
                username: username.trim(),
                project_id: project_id.trim(),
            }));
        }
        Ok(())
    }

    pub async fn create_user_token(&self, username: &str, name: &str) -> Result<IssuedUserToken> {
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
        .execute(self.auth.db().pool())
        .await
        .conflict_with(AuthError::TokenNameAlreadyExists {
            name: name.to_string(),
        })?;
        Ok(IssuedUserToken {
            id,
            name,
            created_at,
            token: TokenSecret(token),
        })
    }

    pub async fn list_user_tokens(&self, username: &str) -> Result<Vec<UserToken>> {
        let user_id = self.user_id(username).await?;
        self.tokens_for(&user_id).await
    }

    pub async fn revoke_user_token(&self, token_id: &str) -> Result<()> {
        let token_id = token_id.trim();
        let result = sqlx::query("DELETE FROM user_tokens WHERE id = ?")
            .bind(token_id)
            .execute(self.auth.db().pool())
            .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::missing(&TokenRef(token_id)));
        }
        Ok(())
    }

    pub async fn reset_password(&self, username: &str, password: Password) -> Result<()> {
        validate_password(&password)?;
        let hash = self.auth.passwords().hash(password).await?;
        let now = now_secs();
        let mut tx = self.auth.db().begin().await?;
        let user_id = user_id_in(&mut tx, username).await?;
        sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
            .bind(hash)
            .bind(&user_id)
            .execute(&mut *tx)
            .await?;
        revoke_in(&mut tx, &user_id, RevocationPlan::Everything, now).await?;
        clear_login_attempts(&mut tx, username).await?;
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
                .fetch_optional(self.auth.db().pool())
                .await?;
        let Some((username, current_hash)) = row else {
            return Err(AppError::missing(&actor.id));
        };
        if !self
            .auth
            .passwords()
            .verify(current_password, current_hash.clone())
            .await?
        {
            return Err(AuthError::CurrentPasswordIncorrect.into());
        }
        validate_password(&new_password)?;
        let new_hash = self.auth.passwords().hash(new_password).await?;
        let now = now_secs();
        let mut tx = self.auth.db().begin().await?;
        let active: Option<(UserId, i64)> =
            sqlx::query_as("SELECT user_id, expires_at FROM auth_sessions WHERE id = ?")
                .bind(session.id().as_str())
                .fetch_optional(&mut *tx)
                .await?;
        match active {
            Some((user_id, expires_at)) if user_id == actor.id && expires_at > now => {}
            _ => {
                return Err(AuthError::CurrentSessionInactive.into());
            }
        }
        let stored_hash: Option<String> =
            sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?")
                .bind(&actor.id)
                .fetch_optional(&mut *tx)
                .await?;
        if stored_hash.as_deref() != Some(current_hash.as_str()) {
            return Err(AuthError::PasswordChangedConcurrently.into());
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

    pub async fn revoke_credentials(&self, username: &str) -> Result<()> {
        self.revoke_for(username, RevocationPlan::Everything).await
    }

    pub async fn revoke_sessions(&self, username: &str) -> Result<()> {
        self.revoke_for(username, RevocationPlan::Sessions).await
    }

    pub async fn revoke_tokens_and_oauth(&self, username: &str) -> Result<()> {
        self.revoke_for(username, RevocationPlan::TokensAndOauth)
            .await
    }

    async fn revoke_for(&self, username: &str, plan: RevocationPlan) -> Result<()> {
        let now = now_secs();
        let mut tx = self.auth.db().begin().await?;
        let user_id = user_id_in(&mut tx, username).await?;
        revoke_in(&mut tx, &user_id, plan, now).await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn list_sessions(&self, username: &str) -> Result<Vec<SessionSummary>> {
        let user_id = self.user_id(username).await?;
        self.sessions_for(&user_id).await
    }

    pub async fn revoke_session(&self, id: &SessionId) -> Result<()> {
        let result = sqlx::query("DELETE FROM auth_sessions WHERE id = ?")
            .bind(id.as_str())
            .execute(self.auth.db().pool())
            .await?;
        if result.rows_affected() == 0 {
            return Err(AppError::missing(id));
        }
        Ok(())
    }

    pub async fn list_connected_apps(&self, username: &str) -> Result<Vec<ConnectedApp>> {
        let user_id = self.user_id(username).await?;
        list_connected_apps(&self.auth, &user_id).await
    }

    pub async fn revoke_connected_app(&self, username: &str, client_id: &str) -> Result<()> {
        let user_id = self.user_id(username).await?;
        revoke_user_app_by_id(&self.auth, &user_id, client_id).await
    }

    async fn user_id(&self, username: &str) -> Result<UserId> {
        let user_id: Option<UserId> =
            sqlx::query_scalar("SELECT id FROM users WHERE username = ? COLLATE NOCASE")
                .bind(username.trim())
                .fetch_optional(self.auth.db().pool())
                .await?;
        user_id.ok_or_else(|| AppError::missing(&UsernameRef(username.trim())))
    }
}

async fn user_id_in(conn: &mut SqliteConnection, username: &str) -> Result<UserId> {
    let user_id: Option<UserId> =
        sqlx::query_scalar("SELECT id FROM users WHERE username = ? COLLATE NOCASE")
            .bind(username.trim())
            .fetch_optional(&mut *conn)
            .await?;
    user_id.ok_or_else(|| AppError::missing(&UsernameRef(username.trim())))
}

async fn revoke_in(
    conn: &mut SqliteConnection,
    user_id: &UserId,
    plan: RevocationPlan,
    now: i64,
) -> Result<()> {
    match plan {
        RevocationPlan::Everything => {
            delete_sessions(conn, user_id, None).await?;
            delete_tokens(conn, user_id).await?;
            revoke_all_for_user(conn, user_id, now).await?;
        }
        RevocationPlan::ExceptSession(session_id) => {
            delete_sessions(conn, user_id, Some(&session_id)).await?;
            delete_tokens(conn, user_id).await?;
            revoke_all_for_user(conn, user_id, now).await?;
        }
        RevocationPlan::Sessions => {
            delete_sessions(conn, user_id, None).await?;
        }
        RevocationPlan::TokensAndOauth => {
            delete_tokens(conn, user_id).await?;
            revoke_all_for_user(conn, user_id, now).await?;
        }
    }
    Ok(())
}

async fn delete_sessions(
    conn: &mut SqliteConnection,
    user_id: &UserId,
    keep: Option<&SessionId>,
) -> Result<()> {
    if let Some(session_id) = keep {
        sqlx::query("DELETE FROM auth_sessions WHERE user_id = ? AND id <> ?")
            .bind(user_id)
            .bind(session_id.as_str())
            .execute(&mut *conn)
            .await?;
    } else {
        sqlx::query("DELETE FROM auth_sessions WHERE user_id = ?")
            .bind(user_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn delete_tokens(conn: &mut SqliteConnection, user_id: &UserId) -> Result<()> {
    sqlx::query("DELETE FROM user_tokens WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

async fn clear_login_attempts(conn: &mut SqliteConnection, username: &str) -> Result<()> {
    sqlx::query("DELETE FROM auth_login_user_attempts WHERE username = ?")
        .bind(username.trim().to_ascii_lowercase())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

fn validate_username(username: &str) -> Result<String> {
    let name = username.trim();
    if name.is_empty() || name.chars().count() > USERNAME_MAX_LENGTH {
        return Err(AuthError::UsernameLength {
            max: USERNAME_MAX_LENGTH,
        }
        .into());
    }
    if name.chars().any(|character| character.is_control()) {
        return Err(AuthError::UsernameControl.into());
    }
    Ok(name.to_owned())
}

fn validate_token_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > TOKEN_NAME_MAX_LENGTH {
        return Err(AuthError::TokenNameLength {
            max: TOKEN_NAME_MAX_LENGTH,
        }
        .into());
    }
    if name.chars().any(|character| character.is_control()) {
        return Err(AuthError::TokenNameControl.into());
    }
    Ok(name.to_owned())
}
