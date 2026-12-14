use schemars::JsonSchema;

use serde::Deserialize;
use serde_json::Value;
use sqlx::{QueryBuilder, Sqlite};

use crate::{
    ActivitySource, DEFAULT_LIMIT, MAX_LIMIT, ProjectId, Result, Sql, validate_limit,
    validate_offset,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, JsonSchema)]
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

fn parse_fields(raw: &str) -> Vec<String> {
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Array(items)) => items
            .into_iter()
            .filter_map(|item| match item {
                Value::String(text) => Some(text),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn parse_changes(raw: Option<&str>) -> Vec<Value> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    if raw.trim().is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Array(items)) => items
            .into_iter()
            .filter(|item| item.get("field").and_then(Value::as_str).is_some())
            .collect(),
        _ => Vec::new(),
    }
}

#[derive(Debug, Clone, serde::Serialize, JsonSchema)]
pub struct ActivityItem {
    pub ts: String,
    pub source: String,
    pub client: Option<String>,
    pub actor: Option<String>,
    pub op: String,
    pub entity: String,
    pub entity_id: String,
    pub fields: Vec<String>,
    pub changes: Vec<Value>,
}

#[derive(Debug, Clone, serde::Serialize, JsonSchema)]
pub struct HistoryItem {
    pub ts: String,
    pub source: String,
    pub client: Option<String>,
    pub actor: Option<String>,
    pub op: String,
    pub fields: Vec<String>,
    pub changes: Vec<Value>,
}

#[derive(Debug, serde::Serialize, JsonSchema)]
pub struct ActivityPage {
    pub items: Vec<ActivityItem>,
    pub total: i64,
    pub ops: Vec<String>,
}

#[derive(Debug, serde::Serialize, JsonSchema)]
pub struct HistoryPage {
    pub items: Vec<HistoryItem>,
    pub total: i64,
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

type SearchRow = (
    String,
    String,
    Option<String>,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
);

type HistoryRow = (
    String,
    String,
    Option<String>,
    String,
    String,
    Option<String>,
    Option<String>,
);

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

    let mut query = QueryBuilder::<Sqlite>::new(
        "SELECT created_at, source, client, op, entity, entity_id, fields, changes, actor FROM activity WHERE 1 = 1",
    );
    push_search(&mut query, search);
    query
        .push(" ORDER BY id DESC LIMIT ")
        .push_bind(limit.get())
        .push(" OFFSET ")
        .push_bind(offset.get());
    let rows: Vec<SearchRow> = query.build_query_as().fetch_all(&mut *conn).await?;
    let items: Vec<ActivityItem> = rows
        .into_iter()
        .map(|row| ActivityItem {
            ts: row.0,
            source: row.1,
            client: row.2,
            actor: row.8,
            op: row.3,
            entity: row.4,
            entity_id: row.5,
            fields: parse_fields(&row.6),
            changes: parse_changes(row.7.as_deref()),
        })
        .collect();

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

    let mut query = QueryBuilder::<Sqlite>::new(
        "SELECT created_at, source, client, op, fields, changes, actor FROM activity WHERE 1 = 1",
    );
    push_history(&mut query, entity, entity_id);
    query
        .push(" ORDER BY id DESC LIMIT ")
        .push_bind(limit.get())
        .push(" OFFSET ")
        .push_bind(offset.get());
    let rows: Vec<HistoryRow> = query.build_query_as().fetch_all(&mut *conn).await?;
    let items: Vec<HistoryItem> = rows
        .into_iter()
        .map(|row| HistoryItem {
            ts: row.0,
            source: row.1,
            client: row.2,
            actor: row.6,
            op: row.3,
            fields: parse_fields(&row.4),
            changes: parse_changes(row.5.as_deref()),
        })
        .collect();
    Ok(HistoryPage { items, total })
}

pub fn validate_activity_search(search: &ActivitySearch) -> Result<()> {
    validate_limit(search.limit, DEFAULT_LIMIT, MAX_LIMIT)?;
    validate_offset(search.offset)?;
    Ok(())
}
