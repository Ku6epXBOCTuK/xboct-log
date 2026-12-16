use schemars::JsonSchema;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, Row, Sqlite, sqlite::SqliteRow};

use super::{now_iso, record_revision, resolve_task_id, resolve_task_id_scoped};
use crate::{AppError, CommentId, Result, Sql, TaskKey, fetch::fetch_by_id, linkify_stable_refs};

pub const MAX_COMMENT_BODY_LENGTH: usize = 20_000;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Comment {
    pub id: CommentId,
    pub task_id: TaskKey,
    pub body: String,
    pub created_at: String,
    pub edited_at: Option<String>,
    pub deleted_at: Option<String>,
}

impl<'r> FromRow<'r, SqliteRow> for Comment {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        let id: String = row.try_get("id")?;
        Ok(Comment {
            id: CommentId::parse(&id).map_err(|error| crate::fetch::unexpected(error.message()))?,
            task_id: TaskKey::new(row.try_get::<String, _>("task_id")?),
            body: row.try_get("body")?,
            created_at: row.try_get("created_at")?,
            edited_at: row.try_get("edited_at")?,
            deleted_at: row.try_get("deleted_at")?,
        })
    }
}

macro_rules! columns {
    () => {
        "c.id, (SELECT key FROM task_keys WHERE task_id = tasks.id) AS task_id, c.body, c.created_at, c.edited_at, c.deleted_at"
    };
}

const SELECT_BY_ID: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM task_comments c JOIN tasks ON tasks.id = c.task_id WHERE c.id = ?"
);

async fn comment_by_id_unscoped(
    conn: &mut sqlx::SqliteConnection,
    id: &CommentId,
) -> Result<Option<Comment>> {
    fetch_by_id(sqlx::query(SELECT_BY_ID).bind(id.as_str()), conn).await
}

pub async fn get_comment(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    id: &CommentId,
) -> Result<Option<Comment>> {
    let mut conn = sql.conn().await?;
    let mut qb = QueryBuilder::<Sqlite>::new(concat!(
        "SELECT ",
        columns!(),
        " FROM task_comments c JOIN tasks ON tasks.id = c.task_id WHERE c.id = "
    ));
    qb.push_bind(id.as_str());
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::Task);
    qb.build_query_as::<Comment>()
        .fetch_optional(&mut *conn)
        .await
        .map_err(AppError::from)
}

pub async fn list_comments(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    task_id: &TaskKey,
) -> Result<Vec<Comment>> {
    let mut conn = sql.conn().await?;
    let task_id = resolve_task_id_scoped(&mut *conn, scope, task_id).await?;
    let mut qb = QueryBuilder::<Sqlite>::new(concat!(
        "SELECT ",
        columns!(),
        " FROM task_comments c JOIN tasks ON tasks.id = c.task_id
         WHERE tasks.id = (SELECT task_id FROM task_keys WHERE key = "
    ));
    qb.push_bind(task_id.as_str());
    qb.push(")");
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::Task);
    qb.push(" AND c.deleted_at IS NULL ORDER BY c.created_at ASC, c.rowid ASC");
    qb.build_query_as::<Comment>()
        .fetch_all(&mut *conn)
        .await
        .map_err(AppError::from)
}

fn normalize_body(body: &str) -> Result<String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation("comment body is required"));
    }
    if trimmed.encode_utf16().count() > MAX_COMMENT_BODY_LENGTH {
        return Err(AppError::validation(format!(
            "comment body is longer than {MAX_COMMENT_BODY_LENGTH} characters"
        )));
    }
    Ok(trimmed.to_owned())
}

pub async fn add_comment(mut sql: impl Sql, task_id: &TaskKey, body: &str) -> Result<Comment> {
    let mut conn = sql.conn().await?;
    let task_id = resolve_task_id(&mut *conn, task_id).await?;
    let body = normalize_body(body)?;
    let body = linkify_stable_refs(&mut *conn, &body).await?;
    let id = CommentId::generate();
    let now = now_iso();

    sqlx::query(
        "INSERT INTO task_comments (id, task_id, body, created_at) VALUES (?, (SELECT task_id FROM task_keys WHERE key = ?), ?, ?)",
    )
    .bind(id.as_str())
    .bind(task_id.as_str())
    .bind(&body)
    .bind(&now)
    .execute(&mut *conn)
    .await?;

    comment_by_id_unscoped(&mut conn, &id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("comment {id} not found")))
}

pub async fn edit_comment(mut sql: impl Sql, id: &CommentId, body: &str) -> Result<Comment> {
    let mut conn = sql.conn().await?;
    let current = comment_by_id_unscoped(&mut conn, id)
        .await?
        .filter(|comment| comment.deleted_at.is_none())
        .ok_or_else(|| AppError::not_found(format!("comment {id} not found")))?;
    let next = normalize_body(body)?;
    let next = linkify_stable_refs(&mut *conn, &next).await?;
    if next == current.body {
        return Ok(current);
    }

    let now = now_iso();
    record_revision(
        &mut conn,
        &current.task_id,
        "comment",
        Some(&current.id),
        &current.body,
        Utc::now(),
    )
    .await?;
    sqlx::query("UPDATE task_comments SET body = ?, edited_at = ? WHERE id = ?")
        .bind(&next)
        .bind(&now)
        .bind(id.as_str())
        .execute(&mut *conn)
        .await?;

    comment_by_id_unscoped(&mut conn, id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("comment {id} not found")))
}

pub async fn delete_comment(mut sql: impl Sql, id: &CommentId) -> Result<Comment> {
    let mut conn = sql.conn().await?;
    comment_by_id_unscoped(&mut conn, id)
        .await?
        .filter(|comment| comment.deleted_at.is_none())
        .ok_or_else(|| AppError::not_found(format!("comment {id} not found")))?;

    sqlx::query("UPDATE task_comments SET deleted_at = ? WHERE id = ?")
        .bind(now_iso())
        .bind(id.as_str())
        .execute(&mut *conn)
        .await?;

    comment_by_id_unscoped(&mut conn, id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("comment {id} not found")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_bodies_like_node() {
        assert_eq!(normalize_body("  hi  ").unwrap(), "hi");
        assert_eq!(
            normalize_body("   ").unwrap_err().message(),
            "comment body is required"
        );
        let long = "a".repeat(MAX_COMMENT_BODY_LENGTH + 1);
        assert_eq!(
            normalize_body(&long).unwrap_err().message(),
            "comment body is longer than 20000 characters"
        );
    }
}
