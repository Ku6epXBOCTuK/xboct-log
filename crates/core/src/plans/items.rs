use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::Serialize;
use sqlx::FromRow;

use crate::{
    AppError, Db, PlanId, PlanNoteId, PlanOrder, Result, TaskKey, TaskUuid, TextRevision,
    common::{monotonic_now_iso, now_iso},
    fetch::fetch_by_id,
    require_plan, require_version, resolve_task_id,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PlanItem {
    pub key: TaskKey,
    pub title: String,
    pub project_id: String,
    pub position: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema, FromRow)]
pub struct PlanNote {
    #[sqlx(try_from = "String")]
    pub id: PlanNoteId,
    #[sqlx(try_from = "String")]
    pub plan_id: PlanId,
    #[sqlx(try_from = "String")]
    pub key: TaskKey,
    pub body: String,
    pub created_at: String,
    pub edited_at: Option<String>,
    pub deleted_at: Option<String>,
}

async fn task_uuid(db: &Db, key: &TaskKey) -> Result<TaskUuid> {
    let id: Option<String> = sqlx::query_scalar("SELECT task_id FROM task_keys WHERE key = ?")
        .bind(key.as_str())
        .fetch_optional(db.pool())
        .await?;
    id.map(|id| TaskUuid::parse(&id))
        .unwrap_or_else(|| Err(AppError::not_found(format!("task {key} not found"))))
}

pub async fn list_plan_items(db: &Db, plan_id: &PlanId) -> Result<Vec<PlanItem>> {
    let order = PlanOrder::load(db, plan_id).await?;
    let mut items = Vec::with_capacity(order.keys().count());
    for key in order.keys() {
        let row: Option<(String, String)> = sqlx::query_as(
            "SELECT title, project_id FROM tasks
             WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
        )
        .bind(key.as_str())
        .fetch_optional(db.pool())
        .await?;
        if let Some((title, project_id)) = row {
            items.push(PlanItem {
                key: key.clone(),
                title,
                project_id,
                position: order.position(key),
            });
        }
    }
    Ok(items)
}

pub async fn add_plan_items(
    db: &Db,
    plan_id: &PlanId,
    task_ids: &[TaskKey],
) -> Result<Vec<PlanItem>> {
    require_plan(db, plan_id).await?;
    let mut uuids = Vec::with_capacity(task_ids.len());
    for key in task_ids {
        let key = resolve_task_id(db, key.as_str()).await?;
        uuids.push(task_uuid(db, &key).await?);
    }
    let mut tx = db.begin().await?;
    let mut position: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(position), 0) FROM plan_positions WHERE plan_id = ?",
    )
    .bind(plan_id.as_str())
    .fetch_one(&mut *tx)
    .await?;
    for uuid in uuids {
        let is_root: Option<i64> = sqlx::query_scalar(
            "SELECT is_root FROM plan_positions WHERE plan_id = ? AND task_id = ?",
        )
        .bind(plan_id.as_str())
        .bind(uuid.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        match is_root {
            Some(1) => {}
            Some(0) => {
                sqlx::query(
                    "UPDATE plan_positions SET is_root = 1 WHERE plan_id = ? AND task_id = ?",
                )
                .bind(plan_id.as_str())
                .bind(uuid.as_str())
                .execute(&mut *tx)
                .await?;
            }
            _ => {
                position += 1024;
                sqlx::query(
                    "INSERT INTO plan_positions (plan_id, task_id, position, is_root)
                     VALUES (?, ?, ?, 1)",
                )
                .bind(plan_id.as_str())
                .bind(uuid.as_str())
                .bind(position)
                .execute(&mut *tx)
                .await?;
            }
        }
    }
    tx.commit().await?;
    list_plan_items(db, plan_id).await
}

pub async fn remove_plan_item(
    db: &Db,
    plan_id: &PlanId,
    task_id: &TaskKey,
) -> Result<Option<PlanItem>> {
    require_plan(db, plan_id).await?;
    let key = resolve_task_id(db, task_id.as_str()).await?;
    let uuid = task_uuid(db, &key).await?;
    let root: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM plan_positions WHERE plan_id = ? AND task_id = ? AND is_root = 1",
    )
    .bind(plan_id.as_str())
    .bind(uuid.as_str())
    .fetch_optional(db.pool())
    .await?;
    if root.is_none() {
        return Ok(None);
    }
    let removed = list_plan_items(db, plan_id)
        .await?
        .into_iter()
        .find(|item| item.key == key.as_str());
    sqlx::query("DELETE FROM plan_positions WHERE plan_id = ? AND task_id = ?")
        .bind(plan_id.as_str())
        .bind(uuid.as_str())
        .execute(db.pool())
        .await?;
    Ok(removed)
}

pub async fn reorder_plan_items(
    db: &Db,
    plan_id: &PlanId,
    keys: &[TaskKey],
) -> Result<Vec<PlanItem>> {
    require_plan(db, plan_id).await?;
    let members = list_plan_items(db, plan_id).await?;
    if members.len() != keys.len() {
        return Err(AppError::validation(format!(
            "plan {plan_id} has {} members, reorder lists {}",
            members.len(),
            keys.len()
        )));
    }
    let member_keys: BTreeSet<&TaskKey> = members.iter().map(|item| &item.key).collect();
    let mut seen = BTreeSet::new();
    for key in keys {
        if !member_keys.contains(key) {
            return Err(AppError::validation(format!(
                "key {key} is not a member of plan {plan_id}"
            )));
        }
        if !seen.insert(key) {
            return Err(AppError::validation(format!(
                "duplicate key {key} in reorder"
            )));
        }
    }
    let order = PlanOrder::load(db, plan_id).await?;
    order.validate_order(keys)?;
    let roots = list_plan_roots(db, plan_id).await?;
    let mut ids = Vec::with_capacity(keys.len());
    for key in keys {
        ids.push(task_uuid(db, key).await?);
    }

    let mut tx = db.begin().await?;
    for (index, (key, id)) in keys.iter().zip(ids).enumerate() {
        sqlx::query(
            "INSERT INTO plan_positions (plan_id, task_id, position, is_root)
             VALUES (?, ?, ?, ?)
             ON CONFLICT (plan_id, task_id) DO UPDATE SET position = excluded.position",
        )
        .bind(plan_id.as_str())
        .bind(id.as_str())
        .bind((index as i64 + 1) * 1024)
        .bind(roots.contains_key(key))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    list_plan_items(db, plan_id).await
}

pub async fn list_plan_roots(db: &Db, plan_id: &PlanId) -> Result<BTreeMap<TaskKey, TaskUuid>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT keys.key, positions.task_id
         FROM plan_positions positions
         JOIN task_keys keys ON keys.task_id = positions.task_id
         WHERE positions.plan_id = ? AND positions.is_root = 1",
    )
    .bind(plan_id.as_str())
    .fetch_all(db.pool())
    .await?;
    rows.into_iter()
        .map(|(key, id)| Ok((TaskKey::from(key), TaskUuid::parse(&id)?)))
        .collect()
}

pub async fn list_plan_notes(db: &Db, plan_id: &PlanId) -> Result<Vec<PlanNote>> {
    let rows = sqlx::query_as::<_, PlanNote>(
        "SELECT pn.id, pn.plan_id, pn.body, pn.created_at, pn.edited_at, pn.deleted_at,
                (SELECT key FROM task_keys WHERE task_id = t.id) AS key
         FROM plan_notes pn
         JOIN tasks t ON t.id = pn.task_id
         WHERE pn.plan_id = ? AND pn.deleted_at IS NULL
         ORDER BY pn.created_at, pn.id",
    )
    .bind(plan_id.as_str())
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

async fn require_plan_item(db: &Db, plan_id: &PlanId, task_id: &TaskKey) -> Result<TaskUuid> {
    let key = resolve_task_id(db, task_id.as_str()).await?;
    let uuid = task_uuid(db, &key).await?;
    let member: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM plan_members WHERE plan_id = ? AND task_id = ?")
            .bind(plan_id.as_str())
            .bind(uuid.as_str())
            .fetch_optional(db.pool())
            .await?;
    if member.is_none() {
        return Err(AppError::validation(format!(
            "task {key} is not an item of plan {plan_id}; add it to the plan with plans_items_add, then retry plans_notes_add"
        )));
    }
    Ok(uuid)
}

pub async fn add_plan_note(
    db: &Db,
    plan_id: &PlanId,
    task_id: &TaskKey,
    body: &str,
) -> Result<PlanNote> {
    require_plan(db, plan_id).await?;
    let body = body.trim();
    if body.is_empty() {
        return Err(AppError::validation("note body is required"));
    }
    let uuid = require_plan_item(db, plan_id, task_id).await?;
    let id = PlanNoteId::generate();
    let now = now_iso();
    sqlx::query(
        "INSERT INTO plan_notes (id, plan_id, task_id, body, created_at)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(id.as_str())
    .bind(plan_id.as_str())
    .bind(uuid.as_str())
    .bind(body)
    .bind(&now)
    .execute(db.pool())
    .await?;
    get_plan_note(db, &id).await
}

async fn get_plan_note(db: &Db, id: &PlanNoteId) -> Result<PlanNote> {
    fetch_by_id(
        sqlx::query(
            "SELECT pn.id, pn.plan_id, pn.body, pn.created_at, pn.edited_at, pn.deleted_at,
                    (SELECT key FROM task_keys WHERE task_id = t.id) AS key
             FROM plan_notes pn
             JOIN tasks t ON t.id = pn.task_id
             WHERE pn.id = ?",
        )
        .bind(id.as_str()),
        db.pool(),
    )
    .await?
    .ok_or_else(|| AppError::not_found(format!("plan note {id} not found")))
}

pub async fn edit_plan_note(
    db: &Db,
    id: &PlanNoteId,
    body: &str,
    expected_edited_at: Option<&str>,
) -> Result<PlanNote> {
    let body = body.trim();
    if body.is_empty() {
        return Err(AppError::validation("note body is required"));
    }
    let mut tx = db.begin().await?;
    let current = fetch_by_id::<PlanNote, _>(
        sqlx::query(
            "SELECT pn.id, pn.plan_id, pn.body, pn.created_at, pn.edited_at, pn.deleted_at,
                    (SELECT key FROM task_keys WHERE task_id = t.id) AS key
             FROM plan_notes pn
             JOIN tasks t ON t.id = pn.task_id
             WHERE pn.id = ?",
        )
        .bind(id.as_str()),
        &mut *tx,
    )
    .await?
    .ok_or_else(|| AppError::not_found(format!("plan note {id} not found")))?;
    if current.deleted_at.is_some() {
        return Err(AppError::not_found(format!("plan note {id} not found")));
    }
    let version = current
        .edited_at
        .as_deref()
        .unwrap_or(current.created_at.as_str());
    require_version(&format!("plan note {id}"), version, expected_edited_at)?;
    if current.body != body {
        let now = monotonic_now_iso(version);
        sqlx::query(
            "INSERT INTO text_revisions (entity, entity_id, field, body, created_at)
             VALUES ('plan_note', ?, 'body', ?, ?)",
        )
        .bind(current.id.as_str())
        .bind(&current.body)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE plan_notes SET body = ?, edited_at = ? WHERE id = ?")
            .bind(body)
            .bind(&now)
            .bind(current.id.as_str())
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    get_plan_note(db, &current.id).await
}

pub async fn delete_plan_note(db: &Db, id: &PlanNoteId) -> Result<PlanNote> {
    let current = get_plan_note(db, id).await?;
    if current.deleted_at.is_none() {
        let now = now_iso();
        sqlx::query("UPDATE plan_notes SET deleted_at = ? WHERE id = ?")
            .bind(&now)
            .bind(current.id.as_str())
            .execute(db.pool())
            .await?;
    }
    get_plan_note(db, &current.id).await
}

pub async fn restore_plan_note(db: &Db, id: &PlanNoteId) -> Result<PlanNote> {
    let current = get_plan_note(db, id).await?;
    if current.deleted_at.is_some() {
        sqlx::query("UPDATE plan_notes SET deleted_at = NULL WHERE id = ?")
            .bind(current.id.as_str())
            .execute(db.pool())
            .await?;
    }
    get_plan_note(db, &current.id).await
}

pub async fn list_deleted_plan_notes(db: &Db, plan_id: &PlanId) -> Result<Vec<PlanNote>> {
    let rows = sqlx::query_as::<_, PlanNote>(
        "SELECT pn.id, pn.plan_id, pn.body, pn.created_at, pn.edited_at, pn.deleted_at,
                (SELECT key FROM task_keys WHERE task_id = t.id) AS key
         FROM plan_notes pn
         JOIN tasks t ON t.id = pn.task_id
         WHERE pn.plan_id = ? AND pn.deleted_at IS NOT NULL
         ORDER BY pn.deleted_at DESC, pn.id",
    )
    .bind(plan_id.as_str())
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

pub async fn list_plan_note_revisions(db: &Db, id: &PlanNoteId) -> Result<Vec<TextRevision>> {
    get_plan_note(db, id).await?;
    let rows = sqlx::query_as::<_, TextRevision>(
        "SELECT id, entity, entity_id, field, body, created_at FROM text_revisions
         WHERE entity = 'plan_note' AND entity_id = ? ORDER BY id DESC",
    )
    .bind(id.as_str())
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}
#[cfg(test)]
mod tests;
