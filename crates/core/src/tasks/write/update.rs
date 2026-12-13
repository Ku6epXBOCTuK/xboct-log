use super::*;

use crate::linkify_stable_refs;

pub async fn update_task_detailed(
    mut sql: impl Sql,
    id: &TaskKey,
    command: impl Into<TaskUpdate>,
) -> Result<UpdateOutcome> {
    let mut conn = sql.conn().await?;
    let command = command.into();
    if command.is_empty() {
        return Err(AppError::validation(
            "nothing to update: name at least one field or link next to task_id, e.g. {task_id: 'LOG-254', status: 'in-progress'}",
        ));
    }
    let TaskUpdate { patch, links } = command;
    let target = crate::tasks::resolve::resolve_task_id(&mut *conn, id).await?;
    let current = read_task(&mut *conn, &target).await?;
    let next_status = patch
        .status
        .or_else(|| patch.closed_reason.get().copied().map(ClosedReason::status))
        .unwrap_or(current.status);
    if let Some(reason) = patch.closed_reason.get().copied()
        && reason.status() != next_status
    {
        return Err(AppError::validation(format!(
            "closed_reason '{}' requires status '{}'",
            reason.as_str(),
            reason.status().as_str()
        )));
    }
    let needs_blockers = patch.status.is_some_and(|status| {
        status != Status::Blocked && !status.is_closed() && !current.status.is_closed()
    }) || (patch.blocked_reason.is_set()
        && patch.status.is_none()
        && current.status == Status::Blocked);
    let open_blockers = if needs_blockers {
        list_open_blocked_by(&mut conn, target.as_str()).await?
    } else {
        Vec::new()
    };
    if let Some(status) = patch.status
        && status != Status::Blocked
        && !status.is_closed()
        && !current.status.is_closed()
        && !open_blockers.is_empty()
    {
        let ids = open_blockers
            .iter()
            .map(TaskKey::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        return Err(AppError::validation(format!(
            "task {target} has open blocked_by [{ids}]; finish the blockers first with tasks_close (reason fixed) or tasks_update status 'done' before setting status to '{}'",
            status.as_str()
        )));
    }

    let now = now_iso();
    let (blocked_from_status, auto_closed): (Option<String>, i64) = sqlx::query_as(
        "SELECT blocked_from_status, auto_closed FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(target.as_str())
    .fetch_one(&mut *conn)
    .await?;
    let mut before = TaskColumns::from(&current);
    before.blocked_from_status = blocked_from_status;
    before.auto_closed = auto_closed != 0;
    let mut next = before.clone();
    next.updated_at = now.clone();
    let status_touched = patch.status.is_some() || patch.closed_reason.get().is_some();

    let next_epic_id = patch.epic_id.get().or(current.epic_id.as_ref());
    let fields = NormalizedTaskFields::from_values(TaskFieldValues {
        title: patch.title.as_deref().unwrap_or(current.title.as_str()),
        due_at: patch.due_at.as_ref().map(String::as_str),
        blocked_reason: patch.blocked_reason.as_ref().map(String::as_str),
        status: next_status,
        is_epic: patch.is_epic.unwrap_or(current.is_epic),
        epic_id: next_epic_id,
    })?;

    next.title = fields.title;
    if fields.due_at.is_set() {
        next.due_at = fields.due_at.get().cloned();
    }
    if fields.blocked_reason.is_set() {
        next.blocked_reason = fields.blocked_reason.get().cloned();
    }
    if let Some(description) = &patch.description {
        next.description = linkify_stable_refs(&mut *conn, description).await?;
    }

    if status_touched {
        next.status = next_status;
        if next_status.is_closed() && current.closed_at.is_none() {
            next.closed_at = Some(now.clone());
        } else if !next_status.is_closed() {
            next.closed_at = None;
        }
        if next_status == Status::Blocked {
            if current.status != Status::Blocked {
                let previous = if is_restorable_status(current.status) {
                    Some(current.status.as_str().to_string())
                } else {
                    None
                };
                next.blocked_from_status = previous;
            }
        } else {
            next.blocked_from_status = None;
            if current.blocked_reason.is_some() && !patch.blocked_reason.is_set() {
                next.blocked_reason = None;
            }
        }
        if next_status != current.status {
            next.auto_closed = false;
        }
    }

    if !status_touched
        && patch.blocked_reason.is_set()
        && current.blocked_reason.is_some()
        && next.blocked_reason.is_none()
        && let Some(restored) = release_decision(
            current.status,
            before.blocked_from_status.as_deref(),
            false,
            !open_blockers.is_empty(),
            target.as_str(),
        )?
    {
        next.status = restored;
        next.blocked_from_status = None;
        next.auto_closed = false;
    }

    let next_closed_reason = if !next_status.is_closed() {
        Some(None)
    } else if patch.status.is_some_and(|status| status != current.status)
        || patch.closed_reason.is_set()
    {
        Some(
            patch
                .closed_reason
                .get()
                .map(|reason| reason.as_str().to_string()),
        )
    } else {
        None
    };
    if let Some(reason) = next_closed_reason {
        next.closed_reason = reason;
    }

    if let Some(priority) = patch.priority {
        next.priority = priority;
    }
    if patch.estimate.is_set() {
        next.estimate = patch.estimate.get().cloned();
    }
    if patch.assignee.is_set() {
        next.assignee = match patch.assignee.get() {
            Some(name) => Some(crate::resolve_assignee(&mut *conn, name).await?),
            None => None,
        };
    }
    if let Some(is_epic) = patch.is_epic {
        if current.is_epic && !is_epic {
            let (count,): (i64,) = sqlx::query_as(
                "SELECT COUNT(*) FROM tasks WHERE epic_id = (SELECT task_id FROM task_keys WHERE key = ?) AND deleted_at IS NULL",
            )
            .bind(target.as_str())
            .fetch_one(&mut *conn)
            .await?;
            if count > 0 {
                return Err(AppError::validation(format!(
                    "cannot demote an epic with {count} subtask(s): detach or move them first"
                )));
            }
        }
        next.is_epic = is_epic;
    }
    if patch.code_path.is_set() || patch.code_symbol.is_set() {
        let path = match &patch.code_path {
            PatchField::Value(value) => Some(value.as_str()),
            PatchField::Null => None,
            PatchField::Missing => next.code_path.as_deref(),
        };
        let symbol = match &patch.code_symbol {
            PatchField::Value(value) => Some(value.as_str()),
            PatchField::Null => None,
            PatchField::Missing => next.code_symbol.as_deref(),
        };
        let (path, symbol) = normalize_code_ref(path, symbol)?;
        next.code_path = path;
        next.code_symbol = symbol;
    }
    if patch.epic_id.is_set() {
        next.epic_id = match patch.epic_id.get() {
            Some(epic) => Some(
                resolve_epic_id(
                    &mut *conn,
                    epic.as_str(),
                    current.project_id.as_str(),
                    Some(target.as_str()),
                )
                .await?,
            ),
            None => None,
        };
    }
    if patch.scope_id.is_set() || patch.scope.is_set() {
        let scope_id = resolve_scope_ref(
            &mut *conn,
            patch.scope_id.get().copied().map(ScopeId::get),
            patch.scope.as_ref().map(String::as_str),
            current.project_id.as_str(),
        )
        .await?;
        next.scope_id = scope_id.map(ScopeId::from);
    }
    if let Some(tags) = &patch.tags {
        let tags = normalize_tags(Some(tags));
        next.tags = crate::tags::assign_tags(&mut *conn, &tags).await?;
    }

    let description_changed = TaskColumns::diff(&before, &next).description_changed;

    let closed_now = patch.status.is_some_and(Status::is_closed) && !current.status.is_closed();
    let reopened_now =
        patch.status.is_some_and(|status| !status.is_closed()) && current.status.is_closed();

    if description_changed {
        record_revision(
            &mut conn,
            &target,
            "description",
            None,
            current.description.as_deref().unwrap_or_default(),
            chrono::DateTime::parse_from_rfc3339(&now)
                .map(|value| value.with_timezone(&chrono::Utc))
                .unwrap_or_else(|_| chrono::Utc::now()),
        )
        .await?;
    }
    let mut update = sqlx::query(
        "UPDATE tasks SET title = ?, description = ?, status = ?, priority = ?, is_epic = ?, epic_id = (SELECT task_id FROM task_keys WHERE key = ?), scope_id = ?, code_path = ?, code_symbol = ?, estimate = ?, assignee = ?, due_at = ?, blocked_reason = ?, closed_at = ?, closed_reason = ?, blocked_from_status = ?, auto_closed = ?, updated_at = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    );
    update = update.bind(next.title.as_str());
    update = update.bind(next.description.as_str());
    update = update.bind(next.status.as_str());
    update = update.bind(next.priority.as_str());
    update = update.bind(i64::from(next.is_epic));
    update = update.bind(next.epic_id.as_ref().map(TaskKey::as_str));
    update = update.bind(next.scope_id.map(ScopeId::get));
    update = update.bind(next.code_path.as_deref());
    update = update.bind(next.code_symbol.as_deref());
    update = update.bind(next.estimate.as_ref().map(|value| value.as_str()));
    update = update.bind(next.assignee.as_ref().map(AssigneeName::as_str));
    update = update.bind(next.due_at.as_deref());
    update = update.bind(next.blocked_reason.as_deref());
    update = update.bind(next.closed_at.as_deref());
    update = update.bind(next.closed_reason.as_deref());
    update = update.bind(next.blocked_from_status.as_deref());
    update = update.bind(i64::from(next.auto_closed));
    update = update.bind(next.updated_at.as_str());
    update.bind(target.as_str()).execute(&mut *conn).await?;

    if patch.tags.is_some() {
        sqlx::query(
            "DELETE FROM task_tags WHERE task_id = (SELECT task_id FROM task_keys WHERE key = ?)",
        )
        .bind(target.as_str())
        .execute(&mut *conn)
        .await?;
        for tag in &next.tags {
            sqlx::query(
                "INSERT INTO task_tags (task_id, tag) SELECT id, ? FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
            )
            .bind(tag.as_str())
            .bind(target.as_str())
            .execute(&mut *conn)
            .await?;
        }
    }
    let affected = blocking_downstream(&mut conn, std::slice::from_ref(&target)).await?;
    let reblocked = reopened_now
        && current.status.is_closed()
        && patch.status.is_some_and(is_restorable_status);
    let checked = if reblocked {
        affected.as_slice()
    } else {
        &affected[1..]
    };
    let shifts = sync_blocking_status(&mut conn, checked).await?;

    let mut link_changes = Vec::new();
    let mut link_released = Vec::new();
    for mutation in &links {
        let (kind, outgoing) = mutation.field.kind();
        let (source, destination) = if outgoing {
            (target.clone(), mutation.other_task_id.clone())
        } else {
            (mutation.other_task_id.clone(), target.clone())
        };
        let outcome = match mutation.action {
            LinkAction::Add => {
                add_link_in_tx(&mut conn, kind, &source, &destination, &target).await?
            }
            LinkAction::Remove => {
                remove_link_in_tx(&mut conn, kind, &source, &destination, &target).await?
            }
        };
        link_changes.extend(outcome.changes);
        link_released.extend(
            outcome
                .released
                .into_iter()
                .filter(|link| link.task_id != target),
        );
    }
    let task = read_task(&mut *conn, &target).await?;
    let mut changes = TaskColumns::diff(&before, &TaskColumns::from(&task)).changes;
    changes.extend(
        link_changes
            .into_iter()
            .filter(|change| change.field != TaskField::Status),
    );

    let closed_epic = if closed_now {
        auto_close_epic(&mut *conn, &target, &now).await?
    } else {
        None
    };
    let reopened_epic = if reopened_now {
        reopen_auto_closed_epic(&mut *conn, &target, &now).await?
    } else {
        None
    };
    let mut released = shifts_to_released(shifts);
    released.extend(link_released);
    Ok(UpdateOutcome {
        task,
        changes,
        released,
        closed_epic,
        reopened_epic,
    })
}
