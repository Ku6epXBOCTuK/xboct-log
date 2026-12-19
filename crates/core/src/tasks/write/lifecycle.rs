use super::*;
use crate::TasksError;
use crate::common::{NumberSequence, allocate_number_tx};

pub async fn update_task(
    mut sql: impl Sql,
    id: &TaskKey,
    command: impl Into<TaskUpdate>,
) -> Result<Updated> {
    let mut conn = sql.conn().await?;
    let outcome = update_task_detailed(&mut *conn, id, command.into()).await?;
    let warnings = warnings_for(&mut *conn, &outcome.task).await?;
    Ok(Updated {
        task: outcome.task,
        changes: outcome.changes,
        released: outcome.released,
        warnings,
        closed_epic: outcome.closed_epic,
        reopened_epic: outcome.reopened_epic,
    })
}

pub async fn close_task_detailed(
    mut sql: impl Sql,
    id: &TaskKey,
    reason: ClosedReason,
) -> Result<UpdateOutcome> {
    let mut conn = sql.conn().await?;
    update_task_detailed(
        &mut *conn,
        id,
        TaskUpdate::patch(TaskPatch {
            status: Some(reason.status()),
            closed_reason: PatchField::value(reason),
            ..TaskPatch::default()
        }),
    )
    .await
}

pub async fn close_task(mut sql: impl Sql, id: &TaskKey, reason: ClosedReason) -> Result<Closed> {
    let mut conn = sql.conn().await?;
    let outcome = close_task_detailed(&mut *conn, id, reason).await?;
    let warnings = warnings_for(&mut *conn, &outcome.task).await?;
    Ok(Closed {
        task: outcome.task,
        changes: outcome.changes,
        released: outcome.released,
        warnings,
        closed_epic: outcome.closed_epic,
    })
}

pub(crate) async fn list_blocked_by(mut sql: impl Sql, key: &str) -> Result<Vec<TaskKey>> {
    let mut conn = sql.conn().await?;
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT (SELECT key FROM task_keys WHERE task_id = tasks.id) FROM task_links l JOIN tasks ON tasks.id = l.source_task_id WHERE l.link_type = 'blocks' AND l.target_task_id = (SELECT task_id FROM task_keys WHERE key = ?) AND tasks.deleted_at IS NULL",
    )
    .bind(key)
    .fetch_all(&mut *conn)
    .await?;
    let mut keys: Vec<TaskKey> = rows.into_iter().map(|(key,)| TaskKey::from(key)).collect();
    keys.sort();
    Ok(keys)
}

pub async fn delete_task(mut sql: impl Sql, id: &TaskKey) -> Result<Deleted> {
    let mut conn = sql.conn().await?;
    let target = crate::tasks::resolve::resolve_task_id(&mut *conn, id).await?;
    let info = crate::tasks::sql::blocking_info_for(&mut *conn, &[target.to_string()])
        .await?
        .remove(target.as_str())
        .unwrap_or_default();
    let blocker_ids = info.blocked_by;
    let blocked_ids = info.blocks;
    let mut blocked_before: Vec<(TaskKey, Vec<TaskKey>)> = Vec::new();
    for blocked in &blocked_ids {
        blocked_before.push((
            blocked.clone(),
            list_blocked_by(&mut *conn, blocked.as_str()).await?,
        ));
    }
    let children: Vec<(String,)> = sqlx::query_as(
        "SELECT (SELECT key FROM task_keys WHERE task_id = tasks.id) FROM tasks WHERE epic_id = (SELECT task_id FROM task_keys WHERE key = ?) AND deleted_at IS NULL",
    )
    .bind(target.as_str())
    .fetch_all(&mut *conn)
    .await?;

    let now = now_iso();
    sqlx::query(
        "UPDATE tasks SET epic_id = NULL, updated_at = ? WHERE epic_id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(&now)
    .bind(target.as_str())
    .execute(&mut *conn)
    .await?;
    sqlx::query("UPDATE tasks SET deleted_at = ?, updated_at = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)")
        .bind(&now)
        .bind(&now)
        .bind(target.as_str())
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "DELETE FROM task_links WHERE source_task_id = (SELECT task_id FROM task_keys WHERE key = ?) OR target_task_id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(target.as_str())
    .bind(target.as_str())
    .execute(&mut *conn)
    .await?;
    let outcome = reconcile_status(
        &mut conn,
        &blocked_ids,
        true,
        Some(EpicChange::CloseIfComplete(target.clone())),
        &now,
    )
    .await?;

    let mut released: Vec<ReleasedLink> = shifts_to_released(outcome.shifts);
    for (blocked, before) in &blocked_before {
        let after: Vec<TaskKey> = before
            .iter()
            .filter(|blocker| blocker.as_str() != target.as_str())
            .cloned()
            .collect();
        let changes = vec![change(TaskField::BlockedBy, json!(before), json!(after))];
        match released.iter_mut().find(|link| link.task_id == *blocked) {
            Some(link) => {
                link.changes.splice(0..0, changes);
            }
            None => released.push(ReleasedLink {
                task_id: blocked.clone(),
                changes,
            }),
        }
    }
    for (child,) in children {
        released.push(ReleasedLink {
            task_id: TaskKey::from(child),
            changes: vec![change(TaskField::EpicId, json!(target), Value::Null)],
        });
    }
    Ok(Deleted {
        id: target,
        deleted_at: now.clone(),
        changes: vec![
            change(TaskField::DeletedAt, Value::Null, json!(now)),
            change(TaskField::BlockedBy, json!(blocker_ids), json!([])),
        ],
        released,
        closed_epic: outcome.closed_epic,
    })
}

pub async fn restore_task(mut sql: impl Sql, id: &TaskKey) -> Result<Task> {
    let mut conn = sql.conn().await?;
    let target = crate::tasks::resolve::resolve_task_id_any(&mut *conn, id).await?;
    let task = task_by_key(&mut *conn, target.as_str())
        .await?
        .ok_or_else(|| AppError::missing(&target))?;
    if task.deleted_at.is_none() {
        return Err(TasksError::TaskNotDeleted {
            target: target.to_string(),
        }
        .into());
    }
    let now = now_iso();
    sqlx::query("UPDATE tasks SET deleted_at = NULL, updated_at = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)")
        .bind(&now)
        .bind(target.as_str())
        .execute(&mut *conn)
        .await?;
    read_task(&mut *conn, &target).await
}

pub(crate) async fn collect_subtree(mut sql: impl Sql, root: &str) -> Result<Vec<String>> {
    let mut conn = sql.conn().await?;
    let mut keys = vec![root.to_string()];
    let mut index = 0;
    while index < keys.len() {
        let current = keys[index].clone();
        index += 1;
        let children: Vec<(String,)> = sqlx::query_as(
            "SELECT (SELECT key FROM task_keys WHERE task_id = tasks.id) FROM tasks WHERE tasks.epic_id = (SELECT task_id FROM task_keys WHERE key = ?) ORDER BY tasks.number",
        )
        .bind(&current)
        .fetch_all(&mut *conn)
        .await?;
        for (key,) in children {
            keys.push(key);
        }
    }
    Ok(keys)
}

pub async fn move_task(mut sql: impl Sql, id: &TaskKey, project_id: &str) -> Result<Task> {
    let mut conn = sql.conn().await?;
    let source_key = crate::tasks::resolve::resolve_task_id(&mut *conn, id).await?;
    let task = read_task(&mut *conn, &source_key).await?;
    let target: Option<(String, String)> =
        sqlx::query_as("SELECT id, prefix FROM projects WHERE id = ?")
            .bind(project_id)
            .fetch_optional(&mut *conn)
            .await?;
    let Some((target_id, target_prefix)) = target else {
        return Err(AppError::missing(&crate::ProjectId::new(project_id)));
    };
    if task.project_id.as_str() == target_id {
        return Ok(task);
    }

    let now = now_iso();
    let subtree = collect_subtree(&mut *conn, source_key.as_str()).await?;
    let mut moved_key = String::new();
    for key in subtree {
        sqlx::query(
            "INSERT INTO task_move_history (old_key, task_id, created_at)
             SELECT ?, id, ? FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)
             ON CONFLICT (old_key) DO NOTHING",
        )
        .bind(&key)
        .bind(&now)
        .bind(&key)
        .execute(&mut *conn)
        .await?;
        let number = allocate_number_tx(&mut *conn, NumberSequence::Task(&target_id)).await?;
        if key == source_key.as_str() {
            sqlx::query(
                "UPDATE tasks SET project_id = ?, number = ?, epic_id = NULL, scope_id = NULL, updated_at = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
            )
            .bind(&target_id)
            .bind(number)
            .bind(&now)
            .bind(&key)
            .execute(&mut *conn)
            .await?;
            moved_key = format!("{target_prefix}-{number}");
        } else {
            sqlx::query(
                "UPDATE tasks SET project_id = ?, number = ?, scope_id = NULL, updated_at = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
            )
            .bind(&target_id)
            .bind(number)
            .bind(&now)
            .bind(&key)
            .execute(&mut *conn)
            .await?;
        }
    }
    read_task(&mut *conn, &TaskKey::from(moved_key)).await
}
