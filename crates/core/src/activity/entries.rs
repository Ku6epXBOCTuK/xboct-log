use std::collections::HashMap;

use chrono::{DateTime, Local};
use serde::Serialize;
use serde_json::Value;

use crate::{
    ActivityEntity, ActivitySource, AppError, Db, DocumentIdRef, PlanIdRef, ProjectId, Result,
    ScopeId, TagName, TaskKey, TaskUuid, Tx,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntityId {
    Task(TaskKey),
    Plan(PlanIdRef),
    Document(DocumentIdRef),
    Project(ProjectId),
    Scope(ScopeId),
    Tag(TagName),
}

impl EntityId {
    pub fn parse(entity: ActivityEntity, raw: &str) -> Result<Self> {
        Ok(match entity {
            ActivityEntity::Task => Self::Task(TaskKey::parse(raw)?),
            ActivityEntity::Plan => Self::Plan(PlanIdRef::try_from(raw)?),
            ActivityEntity::Document => Self::Document(DocumentIdRef::try_from(raw)?),
            ActivityEntity::Project => Self::Project(ProjectId::new(raw)),
            ActivityEntity::Scope => {
                let number = raw.trim().parse::<i64>().map_err(|_| {
                    AppError::validation(format!("the scope id {raw} is not a number"))
                })?;
                Self::Scope(ScopeId::new(number))
            }
            ActivityEntity::Tag => Self::Tag(TagName::normalized(raw)),
        })
    }

    pub fn as_text(&self) -> String {
        match self {
            Self::Task(id) => id.as_str().to_owned(),
            Self::Plan(id) => id.as_str().to_owned(),
            Self::Document(id) => id.as_str().to_owned(),
            Self::Project(id) => id.as_str().to_owned(),
            Self::Scope(id) => id.to_string(),
            Self::Tag(id) => id.as_str().to_owned(),
        }
    }
}

impl Serialize for EntityId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.as_text())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ActivityEntry {
    pub entity: ActivityEntity,
    pub entity_id: EntityId,
    pub entity_task_id: Option<TaskUuid>,
    pub fields: Vec<String>,
    pub changes: Vec<Value>,
}

impl ActivityEntry {
    pub fn new(
        entity: ActivityEntity,
        entity_id: EntityId,
        fields: Vec<String>,
        changes: Vec<Value>,
    ) -> Self {
        Self {
            entity,
            entity_id,
            entity_task_id: None,
            fields,
            changes,
        }
    }

    pub fn task(task_id: TaskKey, fields: Vec<String>, changes: Vec<Value>) -> Self {
        Self::new(
            ActivityEntity::Task,
            EntityId::Task(task_id),
            fields,
            changes,
        )
    }
}

async fn task_ids_by_key(
    tx: &mut Tx,
    entries: &[ActivityEntry],
) -> Result<HashMap<String, String>> {
    let mut keys: Vec<String> = Vec::new();
    for entry in entries {
        let key = entry.entity_id.as_text();
        if entry.entity == ActivityEntity::Task && !keys.contains(&key) {
            keys.push(key);
        }
    }
    if keys.is_empty() {
        return Ok(HashMap::new());
    }
    let keys = serde_json::to_string(&keys)?;
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT key, task_id FROM task_keys
         WHERE key IN (SELECT value FROM json_each(?))",
    )
    .bind(keys)
    .fetch_all(&mut **tx)
    .await?;
    Ok(rows.into_iter().collect())
}

pub async fn record_activity(
    tx: &mut Tx,
    source: ActivitySource,
    op: &str,
    entries: &[ActivityEntry],
    client: Option<&str>,
    actor: Option<&crate::Actor>,
    now: DateTime<Local>,
) -> Result<u64> {
    if entries.is_empty() || !crate::sql::table_exists(&mut **tx, "activity").await? {
        return Ok(0);
    }
    let created_at = now
        .with_timezone(&chrono::Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let task_ids = task_ids_by_key(tx, entries).await?;
    for entry in entries {
        let entity_task_id = match &entry.entity_task_id {
            Some(id) => Some(id.clone()),
            None => task_ids
                .get(&entry.entity_id.as_text())
                .map(|id| TaskUuid::parse(id))
                .transpose()?,
        };
        let fields = serde_json::to_string(&entry.fields)
            .map_err(|error| crate::AppError::unexpected(error.to_string()))?;
        let changes = serde_json::to_string(&entry.changes)
            .map_err(|error| crate::AppError::unexpected(error.to_string()))?;
        sqlx::query(
            "INSERT INTO activity (created_at, source, client, op, entity, entity_id, entity_task_id, fields, changes, actor)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&created_at)
        .bind(source.as_str())
        .bind(client)
        .bind(op)
        .bind(entry.entity.as_str())
        .bind(entry.entity_id.as_text())
        .bind(entity_task_id.as_ref().map(TaskUuid::as_str))
        .bind(fields)
        .bind(changes)
        .bind(actor.map(|value| value.name.as_str()))
        .execute(&mut **tx)
        .await?;
    }
    Ok(entries.len() as u64)
}

pub async fn prune_activity(db: &Db, keep_days: i64, now: DateTime<Local>) -> Result<u64> {
    if !db.table_exists("activity").await? {
        return Ok(0);
    }

    let cutoff = (now - chrono::Duration::days(keep_days))
        .with_timezone(&chrono::Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let result = sqlx::query("DELETE FROM activity WHERE created_at < ?")
        .bind(cutoff)
        .execute(db.pool())
        .await?;
    Ok(result.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(hour: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(2026, 1, 4, hour, 0, 0)
            .single()
            .unwrap()
    }

    fn scratch_dir() -> std::path::PathBuf {
        xboct_log_test_support::scratch_dir("activity")
    }

    #[tokio::test]
    async fn removes_entries_older_than_the_window() {
        let dir = scratch_dir();
        let db = Db::open(dir.join("tasks.db")).await.unwrap();
        sqlx::query("CREATE TABLE activity (id INTEGER PRIMARY KEY, created_at TEXT NOT NULL)")
            .execute(db.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO activity (created_at) VALUES ('2025-01-01T00:00:00.000Z')")
            .execute(db.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO activity (created_at) VALUES ('2026-01-03T00:00:00.000Z')")
            .execute(db.pool())
            .await
            .unwrap();

        let removed = prune_activity(&db, 365, at(12)).await.unwrap();
        assert_eq!(removed, 1);
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM activity")
            .fetch_one(db.pool())
            .await
            .unwrap();
        assert_eq!(left, 1);

        db.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn ignores_a_database_without_activity() {
        let dir = scratch_dir();
        let db = Db::open(dir.join("tasks.db")).await.unwrap();
        assert_eq!(prune_activity(&db, 365, at(12)).await.unwrap(), 0);
        db.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn entity_ids_are_typed_by_the_entity() {
        let task = EntityId::parse(ActivityEntity::Task, "log-82").unwrap();
        assert_eq!(
            serde_json::to_value(&task).unwrap(),
            serde_json::json!("LOG-82")
        );
        let plan = EntityId::parse(ActivityEntity::Plan, "PL-1").unwrap();
        assert_eq!(
            serde_json::to_value(&plan).unwrap(),
            serde_json::json!("PL-1")
        );
        let scope = EntityId::parse(ActivityEntity::Scope, "7").unwrap();
        assert_eq!(
            serde_json::to_value(&scope).unwrap(),
            serde_json::json!("7")
        );
        assert!(EntityId::parse(ActivityEntity::Task, "82").is_err());
        assert!(EntityId::parse(ActivityEntity::Scope, "seven").is_err());
    }
}
