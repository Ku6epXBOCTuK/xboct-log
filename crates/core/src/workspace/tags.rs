use schemars::JsonSchema;

use serde::Serialize;
use sqlx::{FromRow, Row, sqlite::SqliteRow};

use crate::common::{SqliteWriteResult, Status, now_iso};
use crate::fetch::fetch_by_id;
use crate::ids::{ProjectId, TagName};
use crate::{AppError, Result, Sql};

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

pub fn tag_name_error(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("tag name is empty".to_string());
    }
    let length = name.encode_utf16().count();
    if length > TAG_NAME_MAX_LENGTH {
        return Some(format!(
            "tag name is too long: {length} characters, max {TAG_NAME_MAX_LENGTH}"
        ));
    }
    let mut bytes = name.bytes();
    let starts_well = bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
    let body_well = bytes.all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
    });
    if !starts_well || !body_well {
        return Some(format!(
            "tag name must start with a-z or 0-9 and contain only ascii a-z, 0-9, dash or underscore: \"{name}\""
        ));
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

pub async fn list_dictionary(mut sql: impl Sql) -> Result<Vec<TagCount>> {
    let mut conn = sql.conn().await?;
    let active = serde_json::to_string(&Status::ACTIVE.map(Status::as_str))?;
    let rows = sqlx::query_as::<_, TagCountRow>(
        "SELECT tags.name AS tag, COUNT(tasks.id) AS count,
            SUM(CASE WHEN tasks.status IN (SELECT value FROM json_each(?)) THEN 1 ELSE 0 END) AS active
         FROM tags
         LEFT JOIN task_tags tt ON tt.tag = tags.name
         LEFT JOIN tasks ON tasks.id = tt.task_id AND tasks.deleted_at IS NULL
         WHERE tags.archived = 0
         GROUP BY tags.name ORDER BY count DESC, tag ASC",
    )
    .bind(active)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| TagCount {
            tag: TagName::new(row.tag),
            count: row.count,
            active: row.active,
        })
        .collect())
}

pub async fn list_tags(mut sql: impl Sql, query: &TagQuery) -> Result<Vec<TagCount>> {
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

    let rows = sqlx::query_as::<_, TagCountRow>(
        "SELECT tt.tag AS tag, COUNT(*) AS count,
            SUM(CASE WHEN tasks.status IN (SELECT value FROM json_each(?)) THEN 1 ELSE 0 END) AS active
         FROM task_tags tt
         JOIN tasks ON tasks.id = tt.task_id
         WHERE tasks.deleted_at IS NULL
            AND tt.tag NOT IN (SELECT name FROM tags WHERE archived = 1)
            AND (json_array_length(?) = 0
                 OR tasks.project_id COLLATE NOCASE IN (SELECT value FROM json_each(?)))
            AND (json_array_length(?) = 0
                 OR tasks.status IN (SELECT value FROM json_each(?)))
         GROUP BY tt.tag ORDER BY count DESC, tag ASC",
    )
    .bind(&active)
    .bind(&project_ids)
    .bind(&project_ids)
    .bind(&statuses)
    .bind(&statuses)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| TagCount {
            tag: TagName::new(row.tag),
            count: row.count,
            active: row.active,
        })
        .collect())
}

pub async fn list_tag_inventory(mut sql: impl Sql) -> Result<Vec<TagInventoryEntry>> {
    let mut conn = sql.conn().await?;
    let active = serde_json::to_string(&Status::ACTIVE.map(Status::as_str))?;
    let rows = sqlx::query_as::<_, TagInventoryRow>(
        "SELECT tags.name AS name, tags.archived AS archived,
                tags.created_at AS created_at,
                (SELECT COUNT(*) FROM task_tags tt
                    JOIN tasks ON tasks.id = tt.task_id
                    WHERE tt.tag = tags.name AND tasks.deleted_at IS NULL) AS count,
                (SELECT COUNT(*) FROM task_tags tt
                    JOIN tasks ON tasks.id = tt.task_id
                    WHERE tt.tag = tags.name AND tasks.deleted_at IS NULL
                        AND tasks.status IN (SELECT value FROM json_each(?))) AS active,
                (SELECT COUNT(*) FROM task_tags tt
                    JOIN tasks ON tasks.id = tt.task_id
                    WHERE tt.tag = tags.name AND tasks.deleted_at IS NULL
                        AND tasks.status = ?) AS backlog
            FROM tags
            ORDER BY tags.archived ASC, count DESC, tags.name ASC",
    )
    .bind(active)
    .bind(Status::Backlog.as_str())
    .fetch_all(&mut *conn)
    .await?;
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
    if let Some(message) = tag_name_error(&name) {
        return Err(AppError::validation(message));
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
                AppError::unexpected(format!("tag {name} disappeared during insert"))
            })
        }
        Err(error) => Err(AppError::from(error)),
    }
}

pub async fn set_tag_archived(mut sql: impl Sql, raw: &str, archived: bool) -> Result<TagRecord> {
    let mut conn = sql.conn().await?;
    let name = normalize_tag_name(raw);
    let Some(existing) = get_tag(&mut *conn, &name).await? else {
        return Err(AppError::not_found(format!("tag {name} not found")));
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
        return Err(AppError::not_found(format!("tag {name} not found")));
    };
    if next == name {
        return Ok(existing);
    }
    if let Some(message) = tag_name_error(&next) {
        return Err(AppError::validation(message));
    }
    sqlx::query("UPDATE tags SET name = ? WHERE name = ?")
        .bind(&next)
        .bind(&name)
        .execute(&mut *conn)
        .await
        .conflict_with(format!("tag {next} already exists"))?;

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
    let dictionary = list_dictionary(&mut *conn).await?;
    let active: Vec<&str> = dictionary.iter().map(|tag| tag.tag.as_str()).collect();
    let mut assigned: Vec<TagName> = Vec::with_capacity(tags.len());
    for tag in tags {
        let name = TagName::normalized(tag.as_str());
        if let Some(message) = tag_name_error(name.as_str()) {
            return Err(AppError::validation(message));
        }
        let resolved = close_tag(name.as_str(), &active)
            .map(str::to_string)
            .unwrap_or_else(|| name.into_string());
        let record = ensure_tag(&mut *conn, &resolved).await?;
        if !assigned.contains(&record.name) {
            assigned.push(record.name);
        }
    }
    Ok(assigned)
}

fn close_tag<'a>(name: &str, active: &'a [&str]) -> Option<&'a str> {
    active
        .iter()
        .copied()
        .filter(|candidate| {
            let distance = edit_distance(name, candidate);
            distance > 0 && distance <= 2 && distance < name.len().max(candidate.len())
        })
        .min_by_key(|candidate| edit_distance(name, candidate))
}

fn edit_distance(left: &str, right: &str) -> usize {
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (i, a) in left.bytes().enumerate() {
        let mut previous = row[0];
        row[0] = i + 1;
        for (j, b) in right.bytes().enumerate() {
            let current = row[j + 1];
            row[j + 1] = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(previous + usize::from(a != b));
            previous = current;
        }
    }
    row[right.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_tag_names_like_node() {
        assert_eq!(normalize_tag_name("  Bug "), "bug");
        assert_eq!(tag_name_error("bug"), None);
        assert_eq!(tag_name_error("design-ui_2"), None);
        assert_eq!(tag_name_error(""), Some("tag name is empty".to_string()));
        assert_eq!(
            tag_name_error(&"a".repeat(21)),
            Some("tag name is too long: 21 characters, max 20".to_string())
        );
        assert_eq!(
            tag_name_error("-bug"),
            Some(
                "tag name must start with a-z or 0-9 and contain only ascii a-z, 0-9, dash or underscore: \"-bug\""
                    .to_string()
            )
        );
        assert!(tag_name_error("b ug").is_some());
        assert!(tag_name_error("büg").is_some());
    }

    #[test]
    fn suggests_the_closest_tag_for_a_typo() {
        let active = ["bug", "docs", "tests", "tech-debt"];
        assert_eq!(close_tag("test", &active), Some("tests"));
        assert_eq!(close_tag("tech-debts", &active), Some("tech-debt"));
        assert_eq!(close_tag("refactor", &active), None);
        assert_eq!(close_tag("bug", &active), None);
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
