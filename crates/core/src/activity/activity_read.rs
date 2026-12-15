use schemars::JsonSchema;

use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{FromRow, QueryBuilder, Sqlite};

use crate::{
    ActivityEntry, ActivitySource, AppError, DEFAULT_LIMIT, LoggedContext, MAX_LIMIT, ProjectId,
    RequestMeta, Result, Sql, Tx, validate_limit, validate_offset,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ActivityEntity {
    Task,
    Plan,
    Document,
    Project,
    Scope,
    Tag,
}

impl ActivityEntity {
    pub fn as_str(self) -> &'static str {
        match self {
            ActivityEntity::Task => "task",
            ActivityEntity::Plan => "plan",
            ActivityEntity::Document => "document",
            ActivityEntity::Project => "project",
            ActivityEntity::Scope => "scope",
            ActivityEntity::Tag => "tag",
        }
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ActivitySearch {
    #[schemars(description = "Surface of the change.")]
    #[serde(default)]
    pub source: Option<ActivitySource>,
    #[schemars(description = "Operation name, for example tasks_update.")]
    #[serde(default)]
    pub op: Option<String>,
    #[schemars(description = "Name of the user who made the change.")]
    #[serde(default)]
    pub actor: Option<String>,
    #[schemars(description = "MCP client label of the call that made the change.")]
    #[serde(default)]
    pub client: Option<String>,
    #[schemars(description = "Instance id of the call that made the change.")]
    #[serde(default)]
    pub instance_id: Option<String>,
    #[schemars(description = "Entity type of the changed object.")]
    #[serde(default)]
    pub entity: Option<ActivityEntity>,
    #[schemars(
        description = "Project id: keeps the project's own events, events of its tasks, scopes and documents."
    )]
    #[serde(default)]
    pub project_id: Option<ProjectId>,
    #[schemars(description = "Start of the period as an ISO date-time.")]
    #[serde(default)]
    pub from: Option<String>,
    #[schemars(description = "End of the period as an ISO date-time.")]
    #[serde(default)]
    pub to: Option<String>,
    #[schemars(description = "Maximum number of events to return (default 50, max 200).")]
    #[serde(default)]
    pub limit: Option<i64>,
    #[schemars(description = "Number of events to skip, for pagination.")]
    #[serde(default)]
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize, JsonSchema, FromRow)]
pub struct ActivityRecord {
    #[sqlx(rename = "created_at")]
    pub ts: String,
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub context: LoggedContext,
    pub op: String,
    pub entity: String,
    pub entity_id: String,
    #[serde(skip)]
    pub entity_task_id: Option<String>,
    #[sqlx(json)]
    pub fields: Vec<String>,
    #[sqlx(json)]
    pub changes: Vec<Value>,
}

impl ActivityRecord {
    pub fn new(
        meta: &RequestMeta,
        op: impl Into<String>,
        entry: &ActivityEntry,
        entity_task_id: Option<String>,
        now: DateTime<Local>,
    ) -> Self {
        let ActivityEntry {
            entity,
            entity_id,
            entity_task_id: _,
            fields,
            changes,
        } = entry;
        Self {
            ts: now
                .with_timezone(&chrono::Utc)
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            context: LoggedContext::from(meta),
            op: op.into(),
            entity: entity.as_str().to_owned(),
            entity_id: entity_id.as_text(),
            entity_task_id,
            fields: fields.clone(),
            changes: changes.clone(),
        }
    }

    pub async fn insert(&self, tx: &mut Tx) -> Result<u64> {
        let Self {
            ts,
            context:
                LoggedContext {
                    source,
                    client,
                    actor,
                    instance_id,
                },
            op,
            entity,
            entity_id,
            entity_task_id,
            fields,
            changes,
        } = self;
        let fields = serde_json::to_string(fields)
            .map_err(|error| AppError::unexpected(error.to_string()))?;
        let changes = serde_json::to_string(changes)
            .map_err(|error| AppError::unexpected(error.to_string()))?;
        let result = sqlx::query(
            "INSERT INTO activity (created_at, source, client, actor, instance_id, op, entity, entity_id, entity_task_id, fields, changes)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(ts)
        .bind(source.as_str())
        .bind(client.as_deref())
        .bind(actor.as_deref())
        .bind(instance_id.as_deref())
        .bind(op)
        .bind(entity)
        .bind(entity_id)
        .bind(entity_task_id.as_deref())
        .bind(fields)
        .bind(changes)
        .execute(&mut **tx)
        .await?;
        Ok(result.rows_affected())
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ActivityPage {
    pub items: Vec<ActivityRecord>,
    pub total: i64,
    pub ops: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct HistoryPage {
    pub items: Vec<ActivityRecord>,
    pub total: i64,
}

fn activity_columns() -> String {
    format!(
        "SELECT created_at, {}, op, entity, entity_id, entity_task_id, fields, changes FROM activity WHERE 1 = 1",
        LoggedContext::select_columns()
    )
}

fn push_search(query: &mut QueryBuilder<Sqlite>, search: &ActivitySearch) {
    if let Some(source) = &search.source {
        query.push(" AND source = ").push_bind(source.as_str());
    }
    if let Some(op) = &search.op {
        query.push(" AND op = ").push_bind(op.as_str());
    }
    if let Some(actor) = &search.actor {
        query.push(" AND actor = ").push_bind(actor.as_str());
    }
    if let Some(client) = &search.client {
        query.push(" AND client = ").push_bind(client.as_str());
    }
    if let Some(instance_id) = &search.instance_id {
        query
            .push(" AND instance_id = ")
            .push_bind(instance_id.as_str());
    }
    if let Some(entity) = &search.entity {
        query.push(" AND entity = ").push_bind(entity.as_str());
    }
    if let Some(project_id) = &search.project_id {
        query
            .push(
                " AND ((entity = 'project' AND entity_id = ",
            )
            .push_bind(project_id.as_str())
            .push(
                " COLLATE NOCASE) OR (entity = 'task' AND (entity_id IN (SELECT (SELECT key FROM task_keys WHERE task_id = t.id) FROM tasks t WHERE t.project_id = ",
            )
            .push_bind(project_id.as_str())
            .push(
                " COLLATE NOCASE) OR entity_task_id IN (SELECT id FROM tasks WHERE project_id = ",
            )
            .push_bind(project_id.as_str())
            .push(
                " COLLATE NOCASE))) OR (entity = 'scope' AND entity_id IN (SELECT CAST(id AS TEXT) FROM scopes WHERE project_id = ",
            )
            .push_bind(project_id.as_str())
            .push(" COLLATE NOCASE) OR (entity = 'document' AND entity_id IN (SELECT id FROM documents WHERE project_id = ")
            .push_bind(project_id.as_str())
            .push(" COLLATE NOCASE))))");
    }
    if let Some(from) = &search.from {
        query.push(" AND created_at >= ").push_bind(from.as_str());
    }
    if let Some(to) = &search.to {
        query.push(" AND created_at <= ").push_bind(to.as_str());
    }
}

fn push_history(query: &mut QueryBuilder<Sqlite>, entity: &str, entity_id: &str) {
    query.push(" AND entity = ").push_bind(entity);
    if entity == "task" {
        query
            .push(" AND (entity_id = ")
            .push_bind(entity_id)
            .push(" OR entity_task_id = (SELECT task_id FROM task_keys WHERE key = ")
            .push_bind(entity_id)
            .push("))");
    } else {
        query.push(" AND entity_id = ").push_bind(entity_id);
    }
}

pub async fn search_activity(mut sql: impl Sql, search: &ActivitySearch) -> Result<ActivityPage> {
    let mut conn = sql.conn().await?;
    if !crate::sql::table_exists(&mut *conn, "activity").await? {
        return Ok(ActivityPage {
            items: Vec::new(),
            total: 0,
            ops: Vec::new(),
        });
    }
    let limit = validate_limit(search.limit, DEFAULT_LIMIT, MAX_LIMIT)?;
    let offset = validate_offset(search.offset)?;

    let mut count = QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM activity WHERE 1 = 1");
    push_search(&mut count, search);
    let total: i64 = count.build_query_scalar().fetch_one(&mut *conn).await?;

    let mut query = QueryBuilder::<Sqlite>::new(activity_columns());
    push_search(&mut query, search);
    query
        .push(" ORDER BY id DESC LIMIT ")
        .push_bind(limit.get())
        .push(" OFFSET ")
        .push_bind(offset.get());
    let items = query.build_query_as().fetch_all(&mut *conn).await?;

    let ops: Vec<String> = sqlx::query_scalar("SELECT DISTINCT op FROM activity ORDER BY op")
        .fetch_all(&mut *conn)
        .await?;
    Ok(ActivityPage { items, total, ops })
}

pub async fn list_activity(
    mut sql: impl Sql,
    entity: &str,
    entity_id: &str,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<HistoryPage> {
    let mut conn = sql.conn().await?;
    if !crate::sql::table_exists(&mut *conn, "activity").await? {
        return Ok(HistoryPage {
            items: Vec::new(),
            total: 0,
        });
    }
    let limit = validate_limit(limit, DEFAULT_LIMIT, MAX_LIMIT)?;
    let offset = validate_offset(offset)?;

    let mut count = QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM activity WHERE 1 = 1");
    push_history(&mut count, entity, entity_id);
    let total: i64 = count.build_query_scalar().fetch_one(&mut *conn).await?;

    let mut query = QueryBuilder::<Sqlite>::new(activity_columns());
    push_history(&mut query, entity, entity_id);
    query
        .push(" ORDER BY id DESC LIMIT ")
        .push_bind(limit.get())
        .push(" OFFSET ")
        .push_bind(offset.get());
    let items = query.build_query_as().fetch_all(&mut *conn).await?;
    Ok(HistoryPage { items, total })
}

pub fn validate_activity_search(search: &ActivitySearch) -> Result<()> {
    validate_limit(search.limit, DEFAULT_LIMIT, MAX_LIMIT)?;
    validate_offset(search.offset)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Db;
    use xboct_log_test_support::scratch_dir;

    async fn db() -> Db {
        let db = Db::open(scratch_dir("activity_records").join("tasks.db"))
            .await
            .unwrap();
        db.migrate().await.unwrap();
        db
    }

    async fn insert_raw(db: &Db, source: &str, fields: &str, changes: &str) {
        sqlx::query(
            "INSERT INTO activity (created_at, source, op, entity, entity_id, fields, changes)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind("2026-01-04T01:00:00.000Z")
        .bind(source)
        .bind("tasks_update")
        .bind("task")
        .bind("LOG-1")
        .bind(fields)
        .bind(changes)
        .execute(db.pool())
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn rejects_malformed_stored_json_and_unknown_source() {
        let db = db().await;
        insert_raw(&db, "ui", "not json", "[]").await;
        assert!(
            list_activity(&db, "task", "LOG-1", None, None)
                .await
                .is_err()
        );

        sqlx::query("DELETE FROM activity")
            .execute(db.pool())
            .await
            .unwrap();
        insert_raw(&db, "ghost", "[]", "[]").await;
        assert!(
            search_activity(&db, &ActivitySearch::default())
                .await
                .is_err()
        );
    }
}
