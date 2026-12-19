use std::path::Path;

use sqlx::SqliteConnection;
use xboct_log_core::{AppError, Config, Db, Result, SourceOperation, UnexpectedError, UserId};

use super::password::{PasswordHasher, dummy_password};
use super::{RevocationPlan, SessionId};

pub(super) struct AuthRepository {
    pub(super) db: Db,
    pub(super) ttl_secs: i64,
    pub(super) dummy_hash: String,
    pub(super) login: LoginLimits,
    pub(super) passwords: PasswordHasher,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct LoginLimits {
    pub(super) max_per_source: i64,
    pub(super) max_per_user: i64,
    pub(super) window_secs: i64,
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

impl AuthRepository {
    pub(super) async fn open(path: impl AsRef<Path>, config: &Config) -> Result<Self> {
        let db = Db::open(path).await?;
        let legacy_users = db.table_exists("users").await? && !users_have_role_column(&db).await?;
        AUTH_MIGRATOR.run(db.pool()).await.map_err(|error| {
            AppError::from(UnexpectedError::Source {
                operation: SourceOperation::AuthMigration,
                source: Box::new(error),
            })
        })?;
        if legacy_users {
            sqlx::query("UPDATE users SET role = 'admin'")
                .execute(db.pool())
                .await?;
        }
        let passwords = PasswordHasher::new();
        let dummy_hash = passwords.hash(dummy_password()).await?;
        Ok(Self {
            db,
            ttl_secs: config.session_ttl_secs,
            dummy_hash,
            login: LoginLimits::from(config),
            passwords,
        })
    }

    pub(super) async fn close(&self) {
        self.db.pool().close().await;
    }
}

pub(super) async fn delete_session(db: &Db, id: &SessionId) -> Result<bool> {
    let result = sqlx::query("DELETE FROM auth_sessions WHERE id = ?")
        .bind(id.as_str())
        .execute(db.pool())
        .await?;
    Ok(result.rows_affected() > 0)
}

pub(super) async fn delete_sessions(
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

pub(super) async fn delete_tokens(conn: &mut SqliteConnection, user_id: &UserId) -> Result<()> {
    sqlx::query("DELETE FROM user_tokens WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub(super) async fn revoke_in(
    conn: &mut SqliteConnection,
    user_id: &UserId,
    plan: RevocationPlan,
    now: i64,
) -> Result<()> {
    match plan {
        RevocationPlan::Everything => {
            delete_sessions(conn, user_id, None).await?;
            delete_tokens(conn, user_id).await?;
            super::oauth::revoke_all_for_user(conn, user_id, now).await?;
        }
        RevocationPlan::ExceptSession(session_id) => {
            delete_sessions(conn, user_id, Some(&session_id)).await?;
            delete_tokens(conn, user_id).await?;
            super::oauth::revoke_all_for_user(conn, user_id, now).await?;
        }
        RevocationPlan::Sessions => {
            delete_sessions(conn, user_id, None).await?;
        }
        RevocationPlan::TokensAndOauth => {
            delete_tokens(conn, user_id).await?;
            super::oauth::revoke_all_for_user(conn, user_id, now).await?;
        }
    }
    Ok(())
}

pub(super) async fn clear_login_attempts(
    conn: &mut SqliteConnection,
    username: &str,
) -> Result<()> {
    sqlx::query("DELETE FROM auth_login_user_attempts WHERE username = ?")
        .bind(username.trim().to_ascii_lowercase())
        .execute(&mut *conn)
        .await?;
    Ok(())
}
