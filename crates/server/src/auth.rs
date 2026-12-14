use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::http::Extensions;
use sha2::{Digest, Sha256};
use xboct_log_core::{ActivitySource, Actor, AppError, Db, RequestMeta, Result};

pub const TOKEN_HEADER: &str = "x-xboct-token";
pub const COOKIE_NAME: &str = "xboct_session";

const USERNAME_MAX_LENGTH: usize = 128;
const PASSWORD_MIN_LENGTH: usize = 12;
const TOKEN_BYTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMode {
    Local,
    Required,
}

impl AuthMode {
    pub fn from_user_count(count: i64) -> Self {
        if count == 0 {
            Self::Local
        } else {
            Self::Required
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    pub actor: Actor,
}

#[derive(Debug, Clone)]
pub struct Auth {
    pub mode: AuthMode,
    pub principal: Option<Principal>,
}

pub(crate) fn from_extensions(extensions: &Extensions) -> Option<&Auth> {
    extensions.get::<Auth>()
}

pub(crate) fn request_meta(
    source: ActivitySource,
    client: Option<String>,
    auth: Option<&Auth>,
    instance_id: &str,
) -> RequestMeta {
    RequestMeta {
        source,
        client,
        actor: auth
            .and_then(|value| value.principal.as_ref())
            .map(|value| value.actor.clone()),
        instance_id: Some(instance_id.to_owned()),
    }
}

pub struct AuthStore {
    db: Db,
    ttl_secs: i64,
}

impl AuthStore {
    pub async fn open(path: impl AsRef<Path>, ttl_secs: i64) -> Result<Self> {
        let db = Db::open(path).await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS users (
                id TEXT PRIMARY KEY,
                username TEXT NOT NULL UNIQUE COLLATE NOCASE,
                password_hash TEXT NOT NULL,
                created_at INTEGER NOT NULL
            )",
        )
        .execute(db.pool())
        .await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS auth_sessions (
                token_hash TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                username TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                expires_at INTEGER NOT NULL,
                FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
            )",
        )
        .execute(db.pool())
        .await?;
        sqlx::query("CREATE INDEX IF NOT EXISTS idx_auth_sessions_user ON auth_sessions(user_id)")
            .execute(db.pool())
            .await?;
        Ok(Self { db, ttl_secs })
    }

    pub async fn close(&self) {
        self.db.pool().close().await;
    }

    pub async fn mode(&self) -> Result<AuthMode> {
        Ok(AuthMode::from_user_count(self.user_count().await?))
    }

    pub async fn user_count(&self) -> Result<i64> {
        sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(self.db.pool())
            .await
            .map_err(Into::into)
    }

    pub async fn list_users(&self) -> Result<Vec<String>> {
        sqlx::query_scalar("SELECT username FROM users ORDER BY username COLLATE NOCASE")
            .fetch_all(self.db.pool())
            .await
            .map_err(Into::into)
    }

    pub async fn create_user(&self, username: &str, password: &str) -> Result<Actor> {
        let username = validate_username(username)?;
        validate_password(password)?;
        let hash = hash_password(password)?;
        let id = random_hex(TOKEN_BYTES)?;
        let result = sqlx::query(
            "INSERT INTO users (id, username, password_hash, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(&username)
        .bind(hash)
        .bind(now_secs())
        .execute(self.db.pool())
        .await;
        match result {
            Ok(_) => Ok(Actor::new(id, username)),
            Err(error) if is_unique_violation(&error) => Err(AppError::conflict(format!(
                "user already exists: {username}"
            ))),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn reset_password(&self, username: &str, password: &str) -> Result<()> {
        validate_password(password)?;
        let hash = hash_password(password)?;
        let mut tx = self.db.pool().begin().await?;
        let updated =
            sqlx::query("UPDATE users SET password_hash = ? WHERE username = ? COLLATE NOCASE")
                .bind(hash)
                .bind(username.trim())
                .execute(&mut *tx)
                .await?;
        if updated.rows_affected() == 0 {
            return Err(AppError::not_found(format!(
                "user not found: {}",
                username.trim()
            )));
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

    pub async fn authenticate(&self, username: &str, password: &str) -> Result<Option<Actor>> {
        let row: Option<(String, String, String)> = sqlx::query_as(
            "SELECT id, username, password_hash FROM users WHERE username = ? COLLATE NOCASE",
        )
        .bind(username.trim())
        .fetch_optional(self.db.pool())
        .await?;
        let Some((id, name, hash)) = row else {
            return Ok(None);
        };
        let parsed = PasswordHash::new(&hash)
            .map_err(|error| AppError::unexpected(format!("invalid password hash: {error}")))?;
        if Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_err()
        {
            return Ok(None);
        }
        Ok(Some(Actor::new(id, name)))
    }

    pub async fn create_session(&self, actor: &Actor) -> Result<String> {
        let token = random_hex(TOKEN_BYTES)?;
        let now = now_secs();
        sqlx::query(
            "INSERT INTO auth_sessions (token_hash, user_id, username, created_at, expires_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(hex_digest(token.as_bytes()))
        .bind(&actor.id)
        .bind(&actor.name)
        .bind(now)
        .bind(now + self.ttl_secs)
        .execute(self.db.pool())
        .await?;
        Ok(token)
    }

    pub async fn resolve_token(&self, token: &str) -> Result<Option<Actor>> {
        let row: Option<(String, String, i64)> = sqlx::query_as(
            "SELECT user_id, username, expires_at FROM auth_sessions WHERE token_hash = ?",
        )
        .bind(hex_digest(token.as_bytes()))
        .fetch_optional(self.db.pool())
        .await?;
        let Some((id, name, expires_at)) = row else {
            return Ok(None);
        };
        if expires_at <= now_secs() {
            sqlx::query("DELETE FROM auth_sessions WHERE token_hash = ?")
                .bind(hex_digest(token.as_bytes()))
                .execute(self.db.pool())
                .await?;
            return Ok(None);
        }
        Ok(Some(Actor::new(id, name)))
    }

    pub async fn revoke_token(&self, token: &str) -> Result<()> {
        sqlx::query("DELETE FROM auth_sessions WHERE token_hash = ?")
            .bind(hex_digest(token.as_bytes()))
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

fn hash_password(password: &str) -> Result<String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|error| AppError::unexpected(format!("cannot hash password: {error}")))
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
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(|error| error.code().as_deref() == Some("1555"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use xboct_log_test_support::scratch_dir;

    async fn store() -> AuthStore {
        let dir = scratch_dir("auth-store");
        AuthStore::open(dir.join("auth.db"), 3600).await.unwrap()
    }

    #[test]
    fn derives_the_mode_from_the_user_count() {
        assert_eq!(AuthMode::from_user_count(0), AuthMode::Local);
        assert_eq!(AuthMode::from_user_count(1), AuthMode::Required);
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

        assert!(
            store
                .authenticate("alice", "wrong password")
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(
            store
                .authenticate("ALICE", "correct horse battery")
                .await
                .unwrap(),
            Some(actor.clone())
        );

        let token = store.create_session(&actor).await.unwrap();
        assert_ne!(token, "correct horse battery");
        assert_eq!(
            store.resolve_token(&token).await.unwrap(),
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
        assert!(store.resolve_token(&token).await.unwrap().is_none());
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
        assert!(store.resolve_token(&token).await.unwrap().is_none());
        assert!(
            store
                .authenticate("Bob", "first password")
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .authenticate("Bob", "second password")
                .await
                .unwrap()
                .is_some()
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
        let store = AuthStore::open(scratch_dir("auth-expired").join("auth.db"), -1)
            .await
            .unwrap();
        let actor = store
            .create_user("Eve", "long enough password")
            .await
            .unwrap();
        let token = store.create_session(&actor).await.unwrap();
        assert!(store.resolve_token(&token).await.unwrap().is_none());
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM auth_sessions")
            .fetch_one(store.db.pool())
            .await
            .unwrap();
        assert_eq!(count, 0);
        store.close().await;
    }
}
