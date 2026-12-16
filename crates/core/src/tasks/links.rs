use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::SqliteConnection;

use crate::ids::{TaskKey, TaskUuid};
use crate::{AppError, Result, Sql};

use super::model::{FieldDelta, Linked, ReleasedLink, Task, TaskField};
use super::resolve::resolve_task_id;
use super::sql::get_task;
use super::write::{StatusShift, blocking_downstream, shifts_to_released, sync_blocking_status};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkType {
    Blocks,
    RelatesTo,
    Duplicates,
}

impl LinkType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Blocks => "blocks",
            Self::RelatesTo => "relates_to",
            Self::Duplicates => "duplicates",
        }
    }

    pub fn verb(self) -> &'static str {
        match self {
            Self::Blocks => "block",
            Self::RelatesTo => "relates to",
            Self::Duplicates => "duplicate",
        }
    }

    fn symmetric(self) -> bool {
        matches!(self, Self::RelatesTo)
    }
}

#[derive(Debug, Clone, Default)]
pub struct LinkFields {
    pub blocked_by: Vec<TaskKey>,
    pub blocks: Vec<TaskKey>,
    pub relates_to: Vec<TaskKey>,
    pub duplicates: Vec<TaskKey>,
    pub duplicated_by: Vec<TaskKey>,
}

impl LinkFields {
    fn sort(&mut self) {
        for values in [
            &mut self.blocked_by,
            &mut self.blocks,
            &mut self.relates_to,
            &mut self.duplicates,
            &mut self.duplicated_by,
        ] {
            values.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct LinkOutcome {
    pub changes: Vec<FieldDelta>,
    pub released: Vec<ReleasedLink>,
}

async fn task_uuid(conn: &mut SqliteConnection, key: &TaskKey) -> Result<Option<TaskUuid>> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT id FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?) AND deleted_at IS NULL")
            .bind(key.as_str())
            .fetch_optional(&mut *conn)
            .await?;
    row.map(|(id,)| TaskUuid::parse(&id)).transpose()
}

fn ordered_pair<'a>(source: &'a str, target: &'a str, link: LinkType) -> (&'a str, &'a str) {
    if link.symmetric() && target < source {
        (target, source)
    } else {
        (source, target)
    }
}

async fn has_directed_path(
    conn: &mut SqliteConnection,
    link: LinkType,
    from: &str,
    to: &str,
) -> Result<bool> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut stack = vec![from.to_string()];
    while let Some(current) = stack.pop() {
        if current == to {
            return Ok(true);
        }
        if !seen.insert(current.clone()) {
            continue;
        }
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT target_task_id FROM task_links WHERE link_type = ? AND source_task_id = ?",
        )
        .bind(link.as_str())
        .bind(&current)
        .fetch_all(&mut *conn)
        .await?;
        for (next,) in rows {
            if !seen.contains(&next) {
                stack.push(next);
            }
        }
    }
    Ok(false)
}

async fn has_link(
    conn: &mut SqliteConnection,
    link: LinkType,
    source: &str,
    target: &str,
) -> Result<bool> {
    let (source, target) = ordered_pair(source, target, link);
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT 1 FROM task_links WHERE source_task_id = ? AND target_task_id = ? AND link_type = ?",
    )
    .bind(source)
    .bind(target)
    .bind(link.as_str())
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.is_some())
}

async fn insert_link(
    conn: &mut SqliteConnection,
    link: LinkType,
    source: &str,
    target: &str,
) -> Result<()> {
    let (source, target) = ordered_pair(source, target, link);
    sqlx::query(
        "INSERT OR IGNORE INTO task_links (source_task_id, target_task_id, link_type, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(source)
    .bind(target)
    .bind(link.as_str())
    .bind(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub(crate) async fn add_link_tx(
    conn: &mut SqliteConnection,
    link: LinkType,
    source: &str,
    target: &str,
    target_key: &TaskKey,
) -> Result<Vec<StatusShift>> {
    insert_link(conn, link, source, target).await?;
    if link != LinkType::Blocks {
        return Ok(Vec::new());
    }
    let affected = blocking_downstream(conn, std::slice::from_ref(target_key)).await?;
    sync_blocking_status(conn, &affected).await
}

pub(crate) async fn link_fields_tx(conn: &mut SqliteConnection, uuid: &str) -> Result<LinkFields> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT (SELECT key FROM task_keys WHERE task_id = l.source_task_id),
                (SELECT key FROM task_keys WHERE task_id = l.target_task_id),
                l.link_type
         FROM task_links l
         WHERE l.source_task_id = ? OR l.target_task_id = ?",
    )
    .bind(uuid)
    .bind(uuid)
    .fetch_all(&mut *conn)
    .await?;
    let mut fields = LinkFields::default();
    for (source, target, kind) in rows {
        match kind.as_str() {
            "blocks" => {
                if source == uuid {
                    fields.blocks.push(TaskKey::from(target));
                } else {
                    fields.blocked_by.push(TaskKey::from(source));
                }
            }
            "relates_to" => {
                let other = if source == uuid { target } else { source };
                fields.relates_to.push(TaskKey::from(other));
            }
            "duplicates" => {
                if source == uuid {
                    fields.duplicates.push(TaskKey::from(target));
                } else {
                    fields.duplicated_by.push(TaskKey::from(source));
                }
            }
            _ => {}
        }
    }
    fields.sort();
    Ok(fields)
}

async fn link_snapshot_tx(conn: &mut SqliteConnection, uuid: &str) -> Result<(LinkFields, String)> {
    let status: String = sqlx::query_scalar("SELECT status FROM tasks WHERE id = ?")
        .bind(uuid)
        .fetch_one(&mut *conn)
        .await?;
    Ok((link_fields_tx(conn, uuid).await?, status))
}

fn link_changes(
    before: &LinkFields,
    after: &LinkFields,
    status_before: &str,
    status_after: &str,
) -> Vec<FieldDelta> {
    let mut changes = Vec::new();
    for (field, from, to) in [
        (TaskField::BlockedBy, &before.blocked_by, &after.blocked_by),
        (TaskField::RelatesTo, &before.relates_to, &after.relates_to),
        (TaskField::Duplicates, &before.duplicates, &after.duplicates),
    ] {
        let (from, to) = (json!(from), json!(to));
        if from != to {
            changes.push(FieldDelta { field, from, to });
        }
    }
    if status_before != status_after {
        changes.push(FieldDelta {
            field: TaskField::Status,
            from: json!(status_before),
            to: json!(status_after),
        });
    }
    changes
}

pub async fn add_link_in_tx(
    conn: &mut SqliteConnection,
    link: LinkType,
    source_key: &TaskKey,
    target_key: &TaskKey,
    report_key: &TaskKey,
) -> Result<LinkOutcome> {
    let Some(source_uuid) = task_uuid(conn, source_key).await? else {
        return Err(AppError::not_found(format!("task {source_key} not found")));
    };
    let Some(target_uuid) = task_uuid(conn, target_key).await? else {
        return Err(AppError::not_found(format!("task {target_key} not found")));
    };
    if source_uuid == target_uuid {
        return Err(AppError::validation(format!(
            "a task cannot {} itself",
            link.verb()
        )));
    }
    if !link.symmetric()
        && has_directed_path(conn, link, target_uuid.as_str(), source_uuid.as_str()).await?
    {
        return Err(AppError::conflict(format!(
            "{} cycle: {} already {} {}",
            link.as_str(),
            target_key,
            link.as_str(),
            source_key
        )));
    }
    if has_link(conn, link, source_uuid.as_str(), target_uuid.as_str()).await? {
        return Ok(LinkOutcome::default());
    }
    let report_uuid = if report_key == target_key {
        target_uuid.as_str()
    } else {
        source_uuid.as_str()
    };
    let (before, status_before) = link_snapshot_tx(conn, report_uuid).await?;
    let shifts = add_link_tx(
        conn,
        link,
        source_uuid.as_str(),
        target_uuid.as_str(),
        target_key,
    )
    .await?;
    let (after, status_after) = link_snapshot_tx(conn, report_uuid).await?;
    Ok(LinkOutcome {
        changes: link_changes(&before, &after, &status_before, &status_after),
        released: shifts_to_released(shifts),
    })
}

pub async fn link_report(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    key: &TaskKey,
    field: TaskField,
    outcome: LinkOutcome,
    exclude_key: Option<&TaskKey>,
) -> Result<Linked> {
    let mut conn = sql.conn().await?;
    let changes = outcome
        .changes
        .into_iter()
        .filter(|change| change.field == field || change.field == TaskField::Status)
        .collect();
    let released = outcome
        .released
        .into_iter()
        .filter(|link| exclude_key.is_none_or(|excluded| link.task_id != *excluded))
        .collect();
    let task = get_task(&mut *conn, scope, key.as_str()).await?;
    Ok(Linked {
        task,
        changes,
        released,
    })
}

pub async fn add_link_outcome(
    mut sql: impl Sql,
    link: LinkType,
    source_key: &TaskKey,
    target_key: &TaskKey,
    report_key: &TaskKey,
) -> Result<LinkOutcome> {
    let mut conn = sql.conn().await?;
    let source = resolve_task_id(&mut *conn, source_key).await?;
    let target = resolve_task_id(&mut *conn, target_key).await?;
    let report = resolve_task_id(&mut *conn, report_key).await?;
    add_link_in_tx(&mut conn, link, &source, &target, &report).await
}

pub async fn add_link(
    mut sql: impl Sql,
    link: LinkType,
    source_key: &TaskKey,
    target_key: &TaskKey,
) -> Result<Vec<ReleasedLink>> {
    let mut conn = sql.conn().await?;
    Ok(
        add_link_outcome(&mut *conn, link, source_key, target_key, source_key)
            .await?
            .released,
    )
}

pub async fn remove_link_in_tx(
    conn: &mut SqliteConnection,
    link: LinkType,
    source: &TaskKey,
    target: &TaskKey,
    report: &TaskKey,
) -> Result<LinkOutcome> {
    let message = || {
        AppError::not_found(format!(
            "no {} link between {} and {}",
            link.as_str(),
            source,
            target
        ))
    };
    let Some(source_uuid) = task_uuid(conn, source).await? else {
        return Err(message());
    };
    let Some(target_uuid) = task_uuid(conn, target).await? else {
        return Err(message());
    };
    let report_uuid = if report == target {
        target_uuid.as_str()
    } else {
        source_uuid.as_str()
    };
    let (before, status_before) = link_snapshot_tx(conn, report_uuid).await?;
    let affected = if link == LinkType::Blocks {
        blocking_downstream(conn, std::slice::from_ref(target)).await?
    } else {
        Vec::new()
    };
    let (ordered_source, ordered_target) =
        ordered_pair(source_uuid.as_str(), target_uuid.as_str(), link);
    let result = sqlx::query(
        "DELETE FROM task_links WHERE source_task_id = ? AND target_task_id = ? AND link_type = ?",
    )
    .bind(ordered_source)
    .bind(ordered_target)
    .bind(link.as_str())
    .execute(&mut *conn)
    .await?;
    if result.rows_affected() == 0 {
        return Err(message());
    }
    let shifts = if link == LinkType::Blocks {
        sync_blocking_status(conn, &affected).await?
    } else {
        Vec::new()
    };
    let (after, status_after) = link_snapshot_tx(conn, report_uuid).await?;
    Ok(LinkOutcome {
        changes: link_changes(&before, &after, &status_before, &status_after),
        released: shifts_to_released(shifts),
    })
}

pub async fn remove_link_outcome(
    mut sql: impl Sql,
    link: LinkType,
    source_key: &TaskKey,
    target_key: &TaskKey,
    report_key: &TaskKey,
) -> Result<LinkOutcome> {
    let mut conn = sql.conn().await?;
    let source = resolve_task_id(&mut *conn, source_key).await?;
    let target = resolve_task_id(&mut *conn, target_key).await?;
    let report = resolve_task_id(&mut *conn, report_key).await?;
    remove_link_in_tx(&mut conn, link, &source, &target, &report).await
}

pub async fn remove_link(
    mut sql: impl Sql,
    link: LinkType,
    source_key: &TaskKey,
    target_key: &TaskKey,
) -> Result<Vec<ReleasedLink>> {
    let mut conn = sql.conn().await?;
    Ok(
        remove_link_outcome(&mut *conn, link, source_key, target_key, source_key)
            .await?
            .released,
    )
}

pub async fn add_blocker(
    mut sql: impl Sql,
    blocked_key: &TaskKey,
    blocker_key: &TaskKey,
) -> Result<Vec<ReleasedLink>> {
    let mut conn = sql.conn().await?;
    add_link(&mut *conn, LinkType::Blocks, blocker_key, blocked_key).await
}

pub async fn remove_blocker(
    mut sql: impl Sql,
    blocked_key: &TaskKey,
    blocker_key: &TaskKey,
) -> Result<Vec<ReleasedLink>> {
    let mut conn = sql.conn().await?;
    remove_link(&mut *conn, LinkType::Blocks, blocker_key, blocked_key).await
}

pub async fn link_task(mut sql: impl Sql, key: &TaskKey) -> Result<Task> {
    let mut conn = sql.conn().await?;
    super::sql::get_task_unscoped(&mut *conn, key.as_str()).await
}
