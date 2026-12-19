use schemars::JsonSchema;

use serde::Serialize;
use sqlx::{FromRow, QueryBuilder, Row, Sqlite, sqlite::SqliteRow};

use crate::common::{SqliteWriteResult, Status, now_iso};
use crate::fetch::fetch_by_id;
use crate::ids::{ProjectId, TagName};
use crate::{AppError, Result, Sql, WorkspaceError};

pub const TAG_NAME_MAX_LENGTH: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TagCount {
    pub tag: TagName,
    pub count: i64,
    pub active: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TagRecord {
    pub name: TagName,
    pub archived: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TagInventoryEntry {
    #[serde(flatten)]
    pub tag: TagRecord,
    pub count: i64,
    pub active: i64,
    pub backlog: i64,
}

#[derive(Debug, Clone, Default)]
pub struct TagQuery {
    pub project_ids: Vec<ProjectId>,
    pub statuses: Vec<Status>,
}

#[derive(Debug, FromRow)]
struct TagCountRow {
    tag: String,
    count: i64,
    active: i64,
}

#[derive(Debug, FromRow)]
struct TagInventoryRow {
    #[sqlx(flatten)]
    tag: TagRecord,
    count: i64,
    active: i64,
    backlog: i64,
}

pub fn normalize_tag_name(raw: &str) -> String {
    raw.trim().to_lowercase()
}

pub fn tag_name_error(name: &str) -> Option<WorkspaceError> {
    if name.is_empty() {
        return Some(WorkspaceError::TagNameEmpty);
    }
    let length = name.encode_utf16().count();
    if length > TAG_NAME_MAX_LENGTH {
        return Some(WorkspaceError::TagNameTooLong {
            length,
            max: TAG_NAME_MAX_LENGTH,
        });
    }
    let mut bytes = name.bytes();
    let starts_well = bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
    let body_well = bytes.all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
    });
    if !starts_well || !body_well {
        return Some(WorkspaceError::TagNameInvalid {
            name: name.to_string(),
        });
    }
    None
}

impl<'r> FromRow<'r, SqliteRow> for TagRecord {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(TagRecord {
            name: TagName::new(row.get::<String, _>("name")),
            archived: row.get::<i64, _>("archived") == 1,
            created_at: row.get("created_at"),
        })
    }
}

pub async fn get_tag(mut sql: impl Sql, raw: &str) -> Result<Option<TagRecord>> {
    let mut conn = sql.conn().await?;
    fetch_by_id(
        sqlx::query("SELECT name, archived, created_at FROM tags WHERE name = ?")
            .bind(normalize_tag_name(raw)),
        &mut *conn,
    )
    .await
}

pub async fn list_dictionary(mut sql: impl Sql, scope: &crate::ReadScope) -> Result<Vec<TagCount>> {
    let mut conn = sql.conn().await?;
    let active = serde_json::to_string(&Status::ACTIVE.map(Status::as_str))?;
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT tags.name AS tag,
            (SELECT COUNT(*) FROM task_tags tt JOIN tasks t ON t.id = tt.task_id
             WHERE tt.tag = tags.name AND t.deleted_at IS NULL",
    );
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    qb.push(
        ") AS count,
            (SELECT COUNT(*) FROM task_tags tt JOIN tasks t ON t.id = tt.task_id
             WHERE tt.tag = tags.name AND t.deleted_at IS NULL
               AND t.status IN (SELECT value FROM json_each(",
    );
    qb.push_bind(active);
    qb.push("))");
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    qb.push(
        ") AS active
         FROM tags WHERE tags.archived = 0
         GROUP BY tags.name ORDER BY count DESC, tag ASC",
    );
    let rows: Vec<TagCountRow> = qb.build_query_as().fetch_all(&mut *conn).await?;
    Ok(rows
        .into_iter()
        .map(|row| TagCount {
            tag: TagName::new(row.tag),
            count: row.count,
            active: row.active,
        })
        .collect())
}

pub async fn list_tags(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    query: &TagQuery,
) -> Result<Vec<TagCount>> {
    let mut conn = sql.conn().await?;
    let active = serde_json::to_string(&Status::ACTIVE.map(Status::as_str))?;
    let project_ids: Vec<&str> = query.project_ids.iter().map(ProjectId::as_str).collect();
    let project_ids = serde_json::to_string(&project_ids)?;
    let statuses: Vec<&str> = query
        .statuses
        .iter()
        .map(|status| status.as_str())
        .collect();
    let statuses = serde_json::to_string(&statuses)?;

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT tt.tag AS tag, COUNT(*) AS count,
            SUM(CASE WHEN t.status IN (SELECT value FROM json_each(",
    );
    qb.push_bind(active);
    qb.push(
        ")) THEN 1 ELSE 0 END) AS active
         FROM task_tags tt
         JOIN tasks t ON t.id = tt.task_id
         WHERE t.deleted_at IS NULL
            AND tt.tag NOT IN (SELECT name FROM tags WHERE archived = 1)
            AND (json_array_length(",
    );
    qb.push_bind(project_ids.clone());
    qb.push(") = 0 OR t.project_id COLLATE NOCASE IN (SELECT value FROM json_each(");
    qb.push_bind(project_ids);
    qb.push("))) AND (json_array_length(");
    qb.push_bind(statuses.clone());
    qb.push(") = 0 OR t.status IN (SELECT value FROM json_each(");
    qb.push_bind(statuses);
    qb.push(")))");
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    qb.push(" GROUP BY tt.tag ORDER BY count DESC, tag ASC");
    let rows: Vec<TagCountRow> = qb.build_query_as().fetch_all(&mut *conn).await?;
    Ok(rows
        .into_iter()
        .map(|row| TagCount {
            tag: TagName::new(row.tag),
            count: row.count,
            active: row.active,
        })
        .collect())
}

pub async fn list_tag_inventory(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
) -> Result<Vec<TagInventoryEntry>> {
    let mut conn = sql.conn().await?;
    let active = serde_json::to_string(&Status::ACTIVE.map(Status::as_str))?;
    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT tags.name AS name, tags.archived AS archived,
                tags.created_at AS created_at,
                (SELECT COUNT(*) FROM task_tags tt
                    JOIN tasks t ON t.id = tt.task_id
                    WHERE tt.tag = tags.name AND t.deleted_at IS NULL",
    );
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    qb.push(
        ") AS count,
                (SELECT COUNT(*) FROM task_tags tt
                    JOIN tasks t ON t.id = tt.task_id
                    WHERE tt.tag = tags.name AND t.deleted_at IS NULL
                        AND t.status IN (SELECT value FROM json_each(",
    );
    qb.push_bind(active);
    qb.push("))");
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    qb.push(
        ") AS active,
                (SELECT COUNT(*) FROM task_tags tt
                    JOIN tasks t ON t.id = tt.task_id
                    WHERE tt.tag = tags.name AND t.deleted_at IS NULL
                        AND t.status = ",
    );
    qb.push_bind(Status::Backlog.as_str());
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    qb.push(
        ") AS backlog
            FROM tags
            ORDER BY tags.archived ASC, count DESC, tags.name ASC",
    );
    let rows: Vec<TagInventoryRow> = qb.build_query_as().fetch_all(&mut *conn).await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        items.push(TagInventoryEntry {
            tag: row.tag,
            count: row.count,
            active: row.active,
            backlog: row.backlog,
        });
    }
    Ok(items)
}

pub async fn ensure_tag(mut sql: impl Sql, raw: &str) -> Result<TagRecord> {
    let mut conn = sql.conn().await?;
    let name = normalize_tag_name(raw);
    if let Some(error) = tag_name_error(&name) {
        return Err(error.into());
    }
    if let Some(existing) = get_tag(&mut *conn, &name).await? {
        if !existing.archived {
            return Ok(existing);
        }
        sqlx::query("UPDATE tags SET archived = 0 WHERE name = ?")
            .bind(&name)
            .execute(&mut *conn)
            .await?;
        return Ok(TagRecord {
            archived: false,
            ..existing
        });
    }
    let created_at = now_iso();
    let insert = sqlx::query("INSERT INTO tags (name, archived, created_at) VALUES (?, 0, ?)")
        .bind(&name)
        .bind(&created_at)
        .execute(&mut *conn)
        .await;
    match insert {
        Ok(_) => Ok(TagRecord {
            name: TagName::new(name),
            archived: false,
            created_at,
        }),
        Err(error)
            if error
                .as_database_error()
                .is_some_and(|db| db.is_unique_violation()) =>
        {
            get_tag(&mut *conn, &name).await?.ok_or_else(|| {
                AppError::from(WorkspaceError::TagDisappearedDuringInsert { name: name.clone() })
            })
        }
        Err(error) => Err(AppError::from(error)),
    }
}

pub async fn set_tag_archived(mut sql: impl Sql, raw: &str, archived: bool) -> Result<TagRecord> {
    let mut conn = sql.conn().await?;
    let name = normalize_tag_name(raw);
    let Some(existing) = get_tag(&mut *conn, &name).await? else {
        return Err(AppError::missing(&TagName::new(name.as_str())));
    };
    if existing.archived != archived {
        sqlx::query("UPDATE tags SET archived = ? WHERE name = ?")
            .bind(i64::from(archived))
            .bind(&name)
            .execute(&mut *conn)
            .await?;
    }
    Ok(TagRecord {
        archived,
        ..existing
    })
}

pub async fn rename_tag(mut sql: impl Sql, raw: &str, raw_next: &str) -> Result<TagRecord> {
    let mut conn = sql.conn().await?;
    let name = normalize_tag_name(raw);
    let next = normalize_tag_name(raw_next);
    let Some(existing) = get_tag(&mut *conn, &name).await? else {
        return Err(AppError::missing(&TagName::new(name.as_str())));
    };
    if next == name {
        return Ok(existing);
    }
    if let Some(error) = tag_name_error(&next) {
        return Err(error.into());
    }
    sqlx::query("UPDATE tags SET name = ? WHERE name = ?")
        .bind(&next)
        .bind(&name)
        .execute(&mut *conn)
        .await
        .conflict_with(WorkspaceError::TagExists { name: next.clone() })?;

    Ok(TagRecord {
        name: TagName::new(next),
        ..existing
    })
}

pub async fn assign_tags(mut sql: impl Sql, tags: &[TagName]) -> Result<Vec<TagName>> {
    let mut conn = sql.conn().await?;
    if tags.is_empty() {
        return Ok(Vec::new());
    }
    let mut assigned: Vec<TagName> = Vec::with_capacity(tags.len());
    for tag in tags {
        let name = TagName::normalized(tag.as_str());
        if let Some(error) = tag_name_error(name.as_str()) {
            return Err(error.into());
        }
        let record = ensure_tag(&mut *conn, name.as_str()).await?;
        if !assigned.contains(&record.name) {
            assigned.push(record.name);
        }
    }
    Ok(assigned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_tag_names_like_node() {
        assert_eq!(normalize_tag_name("  Bug "), "bug");
        assert_eq!(tag_name_error("bug").map(|error| error.to_string()), None);
        assert_eq!(
            tag_name_error("design-ui_2").map(|error| error.to_string()),
            None
        );
        assert_eq!(
            tag_name_error("").map(|error| error.to_string()),
            Some("tag name is empty".to_string())
        );
        assert_eq!(
            tag_name_error(&"a".repeat(21)).map(|error| error.to_string()),
            Some("tag name is too long: 21 characters, max 20".to_string())
        );
        assert_eq!(
            tag_name_error("-bug").map(|error| error.to_string()),
            Some(
                "tag name must start with a-z or 0-9 and contain only ascii a-z, 0-9, dash or underscore: \"-bug\""
                    .to_string()
            )
        );
        assert!(tag_name_error("b ug").is_some());
        assert!(tag_name_error("büg").is_some());
    }

    #[test]
    fn serializes_a_record_and_an_inventory_entry() {
        let record = TagRecord {
            name: TagName::new("bug"),
            archived: false,
            created_at: "2026-01-01T00:00:00.000Z".to_string(),
        };
        assert_eq!(
            serde_json::to_value(&record).unwrap(),
            serde_json::json!({
                "name": "bug",
                "archived": false,
                "created_at": "2026-01-01T00:00:00.000Z"
            })
        );
        let entry = TagInventoryEntry {
            tag: record,
            count: 2,
            active: 1,
            backlog: 1,
        };
        assert_eq!(
            serde_json::to_value(&entry).unwrap(),
            serde_json::json!({
                "name": "bug",
                "archived": false,
                "created_at": "2026-01-01T00:00:00.000Z",
                "count": 2,
                "active": 1,
                "backlog": 1
            })
        );
    }
}
