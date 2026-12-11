use std::path::Path;

use chrono::Utc;
use rmcp::transport::streamable_http_server::session::{
    SessionState, SessionStore, SessionStoreError,
};
use sqlx::{SqlitePool, query, query_scalar};
use xboct_log_core::Db;

const KEEP_FOR_SECS: i64 = 30 * 24 * 60 * 60;

pub struct SqliteSessionStore {
    db: Db,
}

impl SqliteSessionStore {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, SessionStoreError> {
        let db = Db::open(path).await?;
        query(
            "CREATE TABLE IF NOT EXISTS sessions (
                session_id TEXT PRIMARY KEY,
                saved_at INTEGER NOT NULL,
                state TEXT NOT NULL
            )",
        )
        .execute(db.pool())
        .await?;
        Ok(Self { db })
    }

    pub async fn close(&self) {
        self.db.pool().close().await;
    }

    fn pool(&self) -> &SqlitePool {
        self.db.pool()
    }
}

#[async_trait::async_trait]
impl SessionStore for SqliteSessionStore {
    async fn load(&self, session_id: &str) -> Result<Option<SessionState>, SessionStoreError> {
        let state: Option<String> =
            query_scalar("SELECT state FROM sessions WHERE session_id = ? AND saved_at >= ?")
                .bind(session_id)
                .bind(cutoff())
                .fetch_optional(self.pool())
                .await?;
        state
            .map(|state| serde_json::from_str(&state))
            .transpose()
            .map_err(Into::into)
    }

    async fn store(&self, session_id: &str, state: &SessionState) -> Result<(), SessionStoreError> {
        let state = serde_json::to_string(state)?;
        let mut tx = self.db.begin().await?;
        query(
            "INSERT INTO sessions (session_id, saved_at, state) VALUES (?, ?, ?)
             ON CONFLICT(session_id) DO UPDATE SET saved_at = excluded.saved_at, state = excluded.state",
        )
        .bind(session_id)
        .bind(now())
        .bind(state)
        .execute(&mut *tx)
        .await?;
        query("DELETE FROM sessions WHERE saved_at < ?")
            .bind(cutoff())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn delete(&self, session_id: &str) -> Result<(), SessionStoreError> {
        query("DELETE FROM sessions WHERE session_id = ?")
            .bind(session_id)
            .execute(self.pool())
            .await?;
        Ok(())
    }
}

fn cutoff() -> i64 {
    now() - KEEP_FOR_SECS
}

fn now() -> i64 {
    Utc::now().timestamp()
}
