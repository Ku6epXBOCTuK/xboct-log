use super::*;

pub(crate) async fn auto_close_epic(db: &Db, child: &TaskKey, now: &str) -> Result<Option<Task>> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT (SELECT key FROM task_keys WHERE task_id = epic.id) FROM tasks child JOIN tasks epic ON epic.id = child.epic_id WHERE child.id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(child.as_str())
    .fetch_optional(db.pool())
    .await?;
    let Some((epic_key,)) = row else {
        return Ok(None);
    };
    let epic = read_task(db, &TaskKey::from(epic_key)).await?;
    if epic.status == Status::Blocked || epic.status.is_closed() {
        return Ok(None);
    }
    let counts = count_epic_children_by_status(db, epic.id.as_str()).await?;
    let total = counts.get("total").copied().unwrap_or(0);
    let done = counts.get("done").copied().unwrap_or(0);
    let cancelled = counts.get("cancelled").copied().unwrap_or(0);
    if total == 0 || total > done + cancelled {
        return Ok(None);
    }
    sqlx::query(
        "UPDATE tasks SET status = ?, closed_at = ?, closed_reason = ?, auto_closed = 1, updated_at = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(Status::Done.as_str())
    .bind(now)
    .bind(ClosedReason::Fixed.as_str())
    .bind(now)
    .bind(epic.id.as_str())
    .execute(db.pool())
    .await?;
    Ok(Some(read_task(db, &epic.id).await?))
}

pub(crate) async fn reopen_auto_closed_epic(
    db: &Db,
    child: &TaskKey,
    now: &str,
) -> Result<Option<Task>> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT (SELECT key FROM task_keys WHERE task_id = epic.id) FROM tasks child JOIN tasks epic ON epic.id = child.epic_id WHERE child.id = (SELECT task_id FROM task_keys WHERE key = ?) AND epic.auto_closed = 1",
    )
    .bind(child.as_str())
    .fetch_optional(db.pool())
    .await?;
    let Some((epic_key,)) = row else {
        return Ok(None);
    };
    sqlx::query(
        "UPDATE tasks SET status = ?, closed_at = NULL, closed_reason = NULL, auto_closed = 0, updated_at = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(Status::Open.as_str())
    .bind(now)
    .bind(&epic_key)
    .execute(db.pool())
    .await?;
    Ok(Some(read_task(db, &TaskKey::from(epic_key)).await?))
}

pub(crate) fn is_restorable_status(status: Status) -> bool {
    matches!(status, Status::Backlog | Status::Open | Status::InProgress)
}

pub(crate) fn release_decision(
    current: Status,
    blocked_from: Option<&str>,
    manual_reason_present: bool,
    has_blocker: bool,
    entity: &str,
) -> Result<Option<Status>> {
    if current != Status::Blocked || has_blocker || manual_reason_present {
        return Ok(None);
    }
    let restored = blocked_from
        .map(|value| Status::parse_db(value, entity))
        .transpose()?
        .filter(|status| is_restorable_status(*status))
        .unwrap_or(Status::Open);
    Ok(Some(restored))
}

pub(crate) async fn list_open_blocked_by(
    conn: &mut SqliteConnection,
    key: &str,
) -> Result<Vec<TaskKey>> {
    // NOTE: an epic blocks its own children only while it is blocked; the link stays as history after release.
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT keys.key FROM task_links l
         JOIN tasks source ON source.id = l.source_task_id
         JOIN tasks target ON target.id = l.target_task_id
         JOIN task_keys keys ON keys.task_id = source.id
         WHERE l.link_type = 'blocks'
             AND target.id = (SELECT task_id FROM task_keys WHERE key = ?)
             AND source.deleted_at IS NULL
             AND source.status NOT IN (?, ?)
             AND (source.is_epic = 0 OR target.epic_id IS NULL
                 OR target.epic_id <> source.id OR source.status = 'blocked')
         ORDER BY keys.key",
    )
    .bind(key)
    .bind(Status::Done.as_str())
    .bind(Status::Cancelled.as_str())
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|(key,)| TaskKey::from(key)).collect())
}

pub(crate) async fn has_open_blocked_by(conn: &mut SqliteConnection, key: &str) -> Result<bool> {
    Ok(!list_open_blocked_by(conn, key).await?.is_empty())
}

#[derive(Debug, Clone)]
pub(crate) struct StatusShift {
    pub task_id: TaskKey,
    pub from: Status,
    pub to: Status,
}

pub(crate) fn shifts_to_released(shifts: Vec<StatusShift>) -> Vec<ReleasedLink> {
    shifts
        .into_iter()
        .map(|shift| ReleasedLink {
            task_id: shift.task_id,
            changes: vec![change(
                TaskField::Status,
                json!(shift.from),
                json!(shift.to),
            )],
        })
        .collect()
}

pub(crate) async fn blocking_downstream(
    conn: &mut SqliteConnection,
    roots: &[TaskKey],
) -> Result<Vec<TaskKey>> {
    let mut seen: HashSet<TaskKey> = HashSet::new();
    let mut queue: VecDeque<TaskKey> = VecDeque::new();
    for key in roots {
        if seen.insert(key.clone()) {
            queue.push_back(key.clone());
        }
    }
    let mut ordered = Vec::new();
    while let Some(current) = queue.pop_front() {
        ordered.push(current.clone());
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT keys.key FROM task_links l JOIN tasks target ON target.id = l.target_task_id JOIN task_keys keys ON keys.task_id = target.id WHERE l.link_type = 'blocks' AND l.source_task_id = (SELECT task_id FROM task_keys WHERE key = ?) AND target.deleted_at IS NULL ORDER BY keys.key",
        )
        .bind(current.as_str())
        .fetch_all(&mut *conn)
        .await?;
        for (key,) in rows {
            let key = TaskKey::from(key);
            if seen.insert(key.clone()) {
                queue.push_back(key);
            }
        }
    }
    Ok(ordered)
}

pub(crate) async fn sync_blocking_status(
    conn: &mut SqliteConnection,
    keys: &[TaskKey],
) -> Result<Vec<StatusShift>> {
    let mut shifts = Vec::new();
    for key in keys {
        let row: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT status, blocked_from_status, blocked_reason FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?) AND deleted_at IS NULL",
        )
        .bind(key.as_str())
        .fetch_optional(&mut *conn)
        .await?;
        let Some((status, blocked_from, blocked_reason)) = row else {
            continue;
        };
        let status = Status::parse_db(&status, &format!("task {}", key.as_str()))?;
        if status.is_closed() {
            continue;
        }
        let has_blocker = has_open_blocked_by(conn, key.as_str()).await?;
        if has_blocker {
            if status == Status::Blocked {
                continue;
            }
            let previous = is_restorable_status(status).then(|| status.as_str().to_string());
            sqlx::query(
                "UPDATE tasks SET status = ?, blocked_from_status = ?, updated_at = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
            )
            .bind(Status::Blocked.as_str())
            .bind(previous)
            .bind(now_iso())
            .bind(key.as_str())
            .execute(&mut *conn)
            .await?;
            shifts.push(StatusShift {
                task_id: key.clone(),
                from: status,
                to: Status::Blocked,
            });
        } else if let Some(restored) = release_decision(
            status,
            blocked_from.as_deref(),
            blocked_reason.is_some(),
            false,
            &format!("task {}", key.as_str()),
        )? {
            sqlx::query(
                "UPDATE tasks SET status = ?, blocked_from_status = NULL, updated_at = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
            )
            .bind(restored.as_str())
            .bind(now_iso())
            .bind(key.as_str())
            .execute(&mut *conn)
            .await?;
            shifts.push(StatusShift {
                task_id: key.clone(),
                from: Status::Blocked,
                to: restored,
            });
        }
    }
    Ok(shifts)
}
