use schemars::JsonSchema;
use serde::Serialize;
use sqlx::{QueryBuilder, Row, Sqlite, sqlite::SqliteRow};

use crate::common::now_iso;
use crate::ids::AssigneeName;
use crate::{AppError, Result, Sql};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AssigneeRecord {
    pub name: AssigneeName,
    pub created_at: String,
    pub tasks: i64,
}

impl<'r> sqlx::FromRow<'r, SqliteRow> for AssigneeRecord {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            name: AssigneeName::new(row.get::<String, _>("name")),
            created_at: row.get("created_at"),
            tasks: row.get("tasks"),
        })
    }
}

pub async fn list_assignees(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
) -> Result<Vec<AssigneeRecord>> {
    let mut conn = sql.conn().await?;
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT assignees.name AS name, assignees.created_at AS created_at,
            (SELECT COUNT(*) FROM tasks WHERE tasks.deleted_at IS NULL
                AND ULOWER(tasks.assignee) = ULOWER(assignees.name)",
    );
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::Task);
    qb.push(
        ") AS tasks
         FROM assignees ORDER BY assignees.name COLLATE NOCASE",
    );
    qb.build_query_as::<AssigneeRecord>()
        .fetch_all(&mut *conn)
        .await
        .map_err(Into::into)
}

pub async fn find_assignee(mut sql: impl Sql, raw: &str) -> Result<Option<AssigneeRecord>> {
    let mut conn = sql.conn().await?;
    sqlx::query_as::<_, AssigneeRecord>(
        "SELECT assignees.name AS name, assignees.created_at AS created_at,
            (SELECT COUNT(*) FROM tasks WHERE tasks.deleted_at IS NULL
                AND ULOWER(tasks.assignee) = ULOWER(assignees.name)) AS tasks
         FROM assignees WHERE ULOWER(assignees.name) = ULOWER(?)
         ORDER BY assignees.name COLLATE NOCASE",
    )
    .bind(raw)
    .fetch_optional(&mut *conn)
    .await
    .map_err(Into::into)
}

pub async fn resolve_assignee(mut sql: impl Sql, raw: &AssigneeName) -> Result<AssigneeName> {
    let mut conn = sql.conn().await?;
    if let Some(existing) = find_assignee(&mut *conn, raw.as_str()).await? {
        return Ok(existing.name);
    }
    let known: Vec<String> =
        sqlx::query_scalar("SELECT name FROM assignees ORDER BY name COLLATE NOCASE")
            .fetch_all(&mut *conn)
            .await?;
    let options = known.join(", ");
    Err(AppError::validation(format!(
        "unknown assignee '{}'. Existing assignees: {} ({} total). Add it with assignees_create {{name: \"{}\"}}, then retry the call.",
        raw.as_str(),
        options,
        known.len(),
        raw.as_str()
    )))
}

pub async fn validate_assignee(mut sql: impl Sql, raw: &AssigneeName) -> Result<()> {
    let mut conn = sql.conn().await?;
    resolve_assignee(&mut *conn, raw).await.map(|_| ())
}

pub async fn create_assignee(mut sql: impl Sql, raw: &AssigneeName) -> Result<AssigneeRecord> {
    let mut conn = sql.conn().await?;
    let name = AssigneeName::parse(raw.as_str())?;
    if let Some(existing) = find_assignee(&mut *conn, name.as_str()).await? {
        return Err(AppError::validation(format!(
            "assignee '{}' already exists as '{}'; use the existing name or assignees_rename",
            name.as_str(),
            existing.name
        )));
    }
    let created_at = now_iso();
    sqlx::query("INSERT INTO assignees (name, created_at) VALUES (?, ?)")
        .bind(name.as_str())
        .bind(&created_at)
        .execute(&mut *conn)
        .await
        .map_err(|error| {
            if error
                .as_database_error()
                .is_some_and(|db| db.is_unique_violation())
            {
                AppError::validation(format!("assignee '{}' already exists", name.as_str()))
            } else {
                AppError::from(error)
            }
        })?;
    Ok(AssigneeRecord {
        name,
        created_at,
        tasks: 0,
    })
}

pub async fn rename_assignee(
    mut sql: impl Sql,
    raw: &AssigneeName,
    next_raw: &AssigneeName,
) -> Result<AssigneeRecord> {
    let mut conn = sql.conn().await?;
    let existing = find_assignee(&mut *conn, raw.as_str())
        .await?
        .ok_or_else(|| AppError::not_found(format!("assignee {raw} not found")))?;
    let next = AssigneeName::parse(next_raw.as_str())?;
    if next == existing.name {
        return Ok(existing);
    }
    if let Some(other) = find_assignee(&mut *conn, next.as_str()).await? {
        return Err(AppError::validation(format!(
            "assignee '{}' already exists as '{}'; pick another name",
            next.as_str(),
            other.name
        )));
    }
    sqlx::query("UPDATE assignees SET name = ? WHERE name = ?")
        .bind(next.as_str())
        .bind(existing.name.as_str())
        .execute(&mut *conn)
        .await
        .map_err(|error| {
            if error
                .as_database_error()
                .is_some_and(|db| db.is_unique_violation())
            {
                AppError::validation(format!("assignee '{}' already exists", next.as_str()))
            } else {
                AppError::from(error)
            }
        })?;
    Ok(AssigneeRecord {
        name: next,
        ..existing
    })
}

pub async fn delete_assignee(mut sql: impl Sql, raw: &AssigneeName) -> Result<AssigneeRecord> {
    let mut conn = sql.conn().await?;
    let existing = find_assignee(&mut *conn, raw.as_str())
        .await?
        .ok_or_else(|| AppError::not_found(format!("assignee {raw} not found")))?;
    sqlx::query("DELETE FROM assignees WHERE name = ?")
        .bind(existing.name.as_str())
        .execute(&mut *conn)
        .await?;
    Ok(existing)
}
