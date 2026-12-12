use chrono::{DateTime, Local, SecondsFormat, Utc};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{AppError, Result, Sql, Tx};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotencyKey {
    pub fingerprint: String,
    pub force: bool,
}

pub fn fingerprint(op: &str, canonical: &Value) -> String {
    let digest = Sha256::digest(format!("{op}\nv1\n{canonical}").as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub async fn find_fresh(
    mut sql: impl Sql,
    op: &str,
    key: &IdempotencyKey,
    window_secs: i64,
    now: DateTime<Local>,
) -> Result<Option<Value>> {
    if key.force {
        return Ok(None);
    }
    let mut conn = sql.conn().await?;
    if !crate::sql::table_exists(&mut *conn, "idempotency_receipt").await? {
        return Ok(None);
    }
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT created_at, response FROM idempotency_receipt WHERE op = ? AND fingerprint = ?",
    )
    .bind(op)
    .bind(&key.fingerprint)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((created_at, response)) = row else {
        return Ok(None);
    };
    let created_at = DateTime::parse_from_rfc3339(&created_at)
        .map_err(|error| AppError::unexpected(error.to_string()))?
        .with_timezone(&Local);
    if now.signed_duration_since(created_at).num_seconds() >= window_secs {
        return Ok(None);
    }
    let response =
        serde_json::from_str(&response).map_err(|error| AppError::unexpected(error.to_string()))?;
    Ok(Some(response))
}

pub async fn store(
    tx: &mut Tx,
    op: &str,
    key: &IdempotencyKey,
    now: DateTime<Local>,
    response: &Value,
) -> Result<()> {
    let created_at = now
        .with_timezone(&Utc)
        .to_rfc3339_opts(SecondsFormat::Millis, true);
    let response =
        serde_json::to_string(response).map_err(|error| AppError::unexpected(error.to_string()))?;
    sqlx::query(
        "INSERT INTO idempotency_receipt (op, fingerprint, created_at, response)
         VALUES (?, ?, ?, ?)
         ON CONFLICT (op, fingerprint) DO UPDATE SET
             created_at = excluded.created_at, response = excluded.response",
    )
    .bind(op)
    .bind(&key.fingerprint)
    .bind(created_at)
    .bind(response)
    .execute(&mut **tx)
    .await?;
    Ok(())
}
