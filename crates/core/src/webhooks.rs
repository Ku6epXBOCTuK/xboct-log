use std::fmt;

use schemars::JsonSchema;
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row};

use crate::common::{SqliteWriteResult, now_iso, random::random_hex};
use crate::ids::{ProjectId, WebhookTokenId};
use crate::workspace::projects::{get_project, project_by_id};
use crate::{AppError, AuthError, ReadScope, Result, Sql, WorkspaceError};

pub const WEBHOOK_TOKEN_PREFIX: &str = "xbl_hook_";
pub const WEBHOOK_TOKEN_BYTES: usize = 32;
pub const WEBHOOK_TOKEN_NAME_MAX_LENGTH: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct WebhookToken {
    pub id: WebhookTokenId,
    pub project_id: ProjectId,
    pub name: String,
    pub created_at: String,
    pub revoked_at: Option<String>,
}

#[derive(Clone, Serialize, JsonSchema)]
pub struct IssuedWebhookToken {
    #[serde(flatten)]
    pub record: WebhookToken,
    #[schemars(
        description = "The hook secret. It is shown once and stored only as a hash; keep it out of source control and URLs."
    )]
    pub token: String,
}

impl fmt::Debug for IssuedWebhookToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("IssuedWebhookToken")
            .field("record", &self.record)
            .field("token", &"[redacted]")
            .finish()
    }
}

impl<'r> FromRow<'r, SqliteRow> for WebhookToken {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        let id: String = row.try_get("id")?;
        Ok(WebhookToken {
            id: WebhookTokenId::parse(&id).map_err(crate::fetch::unexpected)?,
            project_id: ProjectId::new(row.try_get::<String, _>("project_id")?),
            name: row.try_get("name")?,
            created_at: row.try_get("created_at")?,
            revoked_at: row.try_get("revoked_at")?,
        })
    }
}

fn webhook_token_hash(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn validate_token_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > WEBHOOK_TOKEN_NAME_MAX_LENGTH {
        return Err(AuthError::TokenNameLength {
            max: WEBHOOK_TOKEN_NAME_MAX_LENGTH,
        }
        .into());
    }
    if name.chars().any(char::is_control) {
        return Err(AuthError::TokenNameControl.into());
    }
    Ok(name.to_owned())
}

pub async fn create_webhook_token(
    mut sql: impl Sql,
    project_id: &str,
    name: &str,
) -> Result<IssuedWebhookToken> {
    let mut conn = sql.conn().await?;
    let project_id = project_id.trim();
    let project = project_by_id(&mut conn, project_id)
        .await?
        .ok_or_else(|| AppError::missing(&ProjectId::new(project_id)))?;
    if project
        .repo
        .as_deref()
        .is_none_or(|repo| repo.trim().is_empty())
    {
        return Err(WorkspaceError::ProjectHasNoRepository {
            id: project.id.to_string(),
        }
        .into());
    }
    let name = validate_token_name(name)?;
    let id = WebhookTokenId::generate();
    let token = format!("{WEBHOOK_TOKEN_PREFIX}{}", random_hex(WEBHOOK_TOKEN_BYTES)?);
    let token_hash = webhook_token_hash(&token);
    let created_at = now_iso();
    sqlx::query(
        "INSERT INTO webhook_tokens (id, project_id, name, token_hash, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(id.as_str())
    .bind(project.id.as_str())
    .bind(&name)
    .bind(&token_hash)
    .bind(&created_at)
    .execute(&mut *conn)
    .await
    .conflict_with(AuthError::TokenNameAlreadyExists { name: name.clone() })?;
    Ok(IssuedWebhookToken {
        record: WebhookToken {
            id,
            project_id: project.id,
            name,
            created_at,
            revoked_at: None,
        },
        token,
    })
}

pub async fn list_webhook_tokens(
    mut sql: impl Sql,
    scope: &ReadScope,
    project_id: &str,
) -> Result<Vec<WebhookToken>> {
    let mut conn = sql.conn().await?;
    let project_id = project_id.trim();
    let project = get_project(&mut *conn, scope, project_id)
        .await?
        .ok_or_else(|| AppError::missing(&ProjectId::new(project_id)))?;
    Ok(sqlx::query_as::<_, WebhookToken>(
        "SELECT id, project_id, name, created_at, revoked_at FROM webhook_tokens WHERE project_id = ? ORDER BY created_at, id",
    )
    .bind(project.id.as_str())
    .fetch_all(&mut *conn)
    .await?)
}

pub async fn webhook_token_by_id(
    mut sql: impl Sql,
    id: &WebhookTokenId,
) -> Result<Option<WebhookToken>> {
    let mut conn = sql.conn().await?;
    Ok(sqlx::query_as::<_, WebhookToken>(
        "SELECT id, project_id, name, created_at, revoked_at FROM webhook_tokens WHERE id = ?",
    )
    .bind(id.as_str())
    .fetch_optional(&mut *conn)
    .await?)
}

pub async fn resolve_webhook_token(mut sql: impl Sql, token: &str) -> Result<Option<WebhookToken>> {
    let mut conn = sql.conn().await?;
    let token_hash = webhook_token_hash(token);
    Ok(sqlx::query_as::<_, WebhookToken>(
        "SELECT id, project_id, name, created_at, revoked_at FROM webhook_tokens WHERE token_hash = ? AND revoked_at IS NULL",
    )
    .bind(token_hash)
    .fetch_optional(&mut *conn)
    .await?)
}

pub async fn revoke_webhook_token(mut sql: impl Sql, id: &WebhookTokenId) -> Result<WebhookToken> {
    let mut conn = sql.conn().await?;
    let current = webhook_token_by_id(&mut *conn, id)
        .await?
        .ok_or_else(|| AppError::missing(id))?;
    if current.revoked_at.is_none() {
        sqlx::query("UPDATE webhook_tokens SET revoked_at = ? WHERE id = ? AND revoked_at IS NULL")
            .bind(now_iso())
            .bind(id.as_str())
            .execute(&mut *conn)
            .await?;
        return webhook_token_by_id(&mut *conn, id)
            .await?
            .ok_or_else(|| AppError::missing(id));
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::projects::{NewProject, create_project};
    use crate::{AppErrorKind, Db};

    async fn database() -> Db {
        let db = Db::open(":memory:").await.unwrap();
        db.migrate().await.unwrap();
        db
    }

    async fn project(db: &Db, repo: Option<&str>) -> ProjectId {
        create_project(
            db,
            NewProject {
                name: "Hooks".to_owned(),
                prefix: "HOK".to_owned(),
                repo: repo.map(|value| Some(value.to_owned())),
            },
        )
        .await
        .unwrap()
        .id
    }

    #[tokio::test]
    async fn stores_only_the_token_hash_and_resolves_the_active_token() {
        let db = database().await;
        let project_id = project(&db, Some("github.com/acme/hooks")).await;
        let issued = create_webhook_token(&db, project_id.as_str(), "ci")
            .await
            .unwrap();
        assert!(issued.token.starts_with(WEBHOOK_TOKEN_PREFIX));
        assert_eq!(issued.token.len(), WEBHOOK_TOKEN_PREFIX.len() + 64);
        assert!(!format!("{issued:?}").contains(&issued.token));

        let stored: String =
            sqlx::query_scalar("SELECT token_hash FROM webhook_tokens WHERE id = ?")
                .bind(issued.record.id.as_str())
                .fetch_one(db.pool())
                .await
                .unwrap();
        assert_eq!(stored.len(), 64);
        assert_ne!(stored, issued.token);
        assert_eq!(stored, webhook_token_hash(&issued.token));

        let resolved = resolve_webhook_token(&db, &issued.token)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(resolved, issued.record);
        assert!(
            resolve_webhook_token(&db, "xbl_hook_wrong")
                .await
                .unwrap()
                .is_none()
        );

        let listed = list_webhook_tokens(
            &db,
            &crate::Access::local().read_scope(),
            project_id.as_str(),
        )
        .await
        .unwrap();
        assert_eq!(listed, vec![issued.record.clone()]);
        let json = serde_json::to_string(&listed).unwrap();
        assert!(!json.contains(&issued.token));
        assert!(!json.contains(&stored));
    }

    #[tokio::test]
    async fn revoke_keeps_history_and_rejects_the_token() {
        let db = database().await;
        let project_id = project(&db, Some("github.com/acme/hooks")).await;
        let issued = create_webhook_token(&db, project_id.as_str(), "ci")
            .await
            .unwrap();
        let revoked = revoke_webhook_token(&db, &issued.record.id).await.unwrap();
        assert!(revoked.revoked_at.is_some());
        assert!(
            resolve_webhook_token(&db, &issued.token)
                .await
                .unwrap()
                .is_none()
        );
        let again = revoke_webhook_token(&db, &issued.record.id).await.unwrap();
        assert_eq!(again, revoked);
        let listed = list_webhook_tokens(
            &db,
            &crate::Access::local().read_scope(),
            project_id.as_str(),
        )
        .await
        .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].revoked_at, revoked.revoked_at);
    }

    #[tokio::test]
    async fn allows_two_active_tokens_and_reuses_a_revoked_name() {
        let db = database().await;
        let project_id = project(&db, Some("github.com/acme/hooks")).await;
        let first = create_webhook_token(&db, project_id.as_str(), "ci")
            .await
            .unwrap();
        let second = create_webhook_token(&db, project_id.as_str(), "ci-next")
            .await
            .unwrap();
        assert_ne!(first.record.id, second.record.id);
        assert_ne!(first.token, second.token);
        let error = create_webhook_token(&db, project_id.as_str(), "ci")
            .await
            .unwrap_err();
        assert_eq!(error.kind(), AppErrorKind::Conflict);

        revoke_webhook_token(&db, &first.record.id).await.unwrap();
        let reused = create_webhook_token(&db, project_id.as_str(), "ci")
            .await
            .unwrap();
        assert_ne!(reused.record.id, first.record.id);
    }

    #[tokio::test]
    async fn rejects_a_project_without_repository_or_missing() {
        let db = database().await;
        let project_id = project(&db, None).await;
        let error = create_webhook_token(&db, project_id.as_str(), "ci")
            .await
            .unwrap_err();
        assert_eq!(error.kind(), AppErrorKind::Validation);
        assert!(error.message().contains("has no repository"), "{error}");

        let error = create_webhook_token(&db, "missing", "ci")
            .await
            .unwrap_err();
        assert_eq!(error.kind(), AppErrorKind::NotFound);
    }
}
