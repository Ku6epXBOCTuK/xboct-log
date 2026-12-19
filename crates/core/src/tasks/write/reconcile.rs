use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClosedStatus {
    Done,
    Cancelled,
}

impl ClosedStatus {
    fn from_status(status: Status) -> Option<Self> {
        match status {
            Status::Done => Some(Self::Done),
            Status::Cancelled => Some(Self::Cancelled),
            _ => None,
        }
    }

    fn status(self) -> Status {
        match self {
            Self::Done => Status::Done,
            Self::Cancelled => Status::Cancelled,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum StatusMode {
    Active(Status),
    Blocked {
        restore_to: Option<Status>,
        reason: Option<String>,
    },
    Closed {
        status: ClosedStatus,
        reason: Option<String>,
        auto_closed: bool,
        closed_at: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskStatus {
    mode: StatusMode,
}

impl TaskStatus {
    pub(crate) fn from_task(task: &Task) -> Self {
        let mode = match task.status {
            Status::Blocked => StatusMode::Blocked {
                restore_to: None,
                reason: task.blocked_reason.clone(),
            },
            Status::Done | Status::Cancelled => StatusMode::Closed {
                status: ClosedStatus::from_status(task.status).expect("closed status"),
                reason: task.closed_reason.clone(),
                auto_closed: false,
                closed_at: task.closed_at.clone(),
            },
            status => StatusMode::Active(status),
        };
        Self { mode }
    }

    fn from_row(
        key: &TaskKey,
        status: String,
        blocked_from: Option<String>,
        blocked_reason: Option<String>,
        closed_at: Option<String>,
        closed_reason: Option<String>,
        auto_closed: i64,
    ) -> Result<Self> {
        let entity = format!("task {}", key.as_str());
        let status = Status::parse_db(&status, &entity)?;
        let mode = match status {
            Status::Blocked => {
                let restore_to = blocked_from
                    .map(|value| Status::parse_db(&value, &entity))
                    .transpose()?
                    .filter(|value| is_restorable_status(*value));
                StatusMode::Blocked {
                    restore_to,
                    reason: blocked_reason,
                }
            }
            Status::Done | Status::Cancelled => StatusMode::Closed {
                status: ClosedStatus::from_status(status).expect("closed status"),
                reason: closed_reason,
                auto_closed: auto_closed != 0,
                closed_at,
            },
            status => StatusMode::Active(status),
        };
        Ok(Self { mode })
    }

    pub(crate) fn status(&self) -> Status {
        match &self.mode {
            StatusMode::Active(status) => *status,
            StatusMode::Blocked { .. } => Status::Blocked,
            StatusMode::Closed { status, .. } => status.status(),
        }
    }

    pub(crate) fn is_closed(&self) -> bool {
        matches!(self.mode, StatusMode::Closed { .. })
    }

    pub(crate) fn is_blocked(&self) -> bool {
        matches!(self.mode, StatusMode::Blocked { .. })
    }

    pub(crate) fn is_auto_closed(&self) -> bool {
        matches!(
            self.mode,
            StatusMode::Closed {
                auto_closed: true,
                ..
            }
        )
    }

    pub(crate) fn blocked_reason(&self) -> Option<&str> {
        match &self.mode {
            StatusMode::Blocked { reason, .. } => reason.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn closed_reason(&self) -> Option<&str> {
        match &self.mode {
            StatusMode::Closed { reason, .. } => reason.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn closed_at(&self) -> Option<&str> {
        match &self.mode {
            StatusMode::Closed { closed_at, .. } => closed_at.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn blocked_from(&self) -> Option<Status> {
        match &self.mode {
            StatusMode::Blocked { restore_to, .. } => *restore_to,
            _ => None,
        }
    }

    pub(crate) fn auto_closed(&self) -> bool {
        self.is_auto_closed()
    }

    pub(crate) fn apply_requested_status(&mut self, next: Status, now: &str) {
        let current = self.status();
        let restore_to = match (&self.mode, next) {
            (StatusMode::Blocked { restore_to, .. }, Status::Blocked) => *restore_to,
            (_, Status::Blocked) => is_restorable_status(current).then_some(current),
            _ => None,
        };
        let blocked_reason = match (&self.mode, next) {
            (StatusMode::Blocked { reason, .. }, Status::Blocked) => reason.clone(),
            _ => None,
        };
        let closed_reason = match (&self.mode, next) {
            (StatusMode::Closed { reason, .. }, Status::Done | Status::Cancelled) => reason.clone(),
            _ => None,
        };
        let closed_at = match (&self.mode, next) {
            (StatusMode::Closed { closed_at, .. }, Status::Done | Status::Cancelled) => {
                closed_at.clone().or_else(|| Some(now.to_string()))
            }
            (_, Status::Done | Status::Cancelled) => Some(now.to_string()),
            _ => None,
        };
        let auto_closed = match &self.mode {
            StatusMode::Closed { auto_closed, .. } if next == current && next.is_closed() => {
                *auto_closed
            }
            _ => false,
        };
        self.mode = match next {
            Status::Blocked => StatusMode::Blocked {
                restore_to,
                reason: blocked_reason,
            },
            Status::Done | Status::Cancelled => StatusMode::Closed {
                status: ClosedStatus::from_status(next).expect("closed status"),
                reason: closed_reason,
                auto_closed,
                closed_at,
            },
            Status::Backlog | Status::Open | Status::InProgress => StatusMode::Active(next),
        };
    }

    pub(crate) fn set_blocked_reason(&mut self, reason: Option<String>) {
        if let StatusMode::Blocked { reason: slot, .. } = &mut self.mode {
            *slot = reason;
        }
    }

    pub(crate) fn set_closed_reason(&mut self, reason: Option<String>) {
        if let StatusMode::Closed { reason: slot, .. } = &mut self.mode {
            *slot = reason;
        }
    }

    fn block_by_link(&mut self) -> bool {
        let StatusMode::Active(status) = self.mode else {
            return false;
        };
        self.mode = StatusMode::Blocked {
            restore_to: is_restorable_status(status).then_some(status),
            reason: None,
        };
        true
    }

    fn release(&mut self) -> bool {
        let StatusMode::Blocked { restore_to, reason } = &self.mode else {
            return false;
        };
        if reason.is_some() {
            return false;
        }
        let target = restore_to
            .filter(|status| is_restorable_status(*status))
            .unwrap_or(Status::Open);
        self.mode = StatusMode::Active(target);
        true
    }

    fn auto_close_as_epic(&mut self, now: &str) -> bool {
        if !matches!(self.mode, StatusMode::Active(_)) {
            return false;
        }
        self.mode = StatusMode::Closed {
            status: ClosedStatus::Done,
            reason: Some(ClosedReason::Fixed.as_str().to_string()),
            auto_closed: true,
            closed_at: Some(now.to_string()),
        };
        true
    }

    fn reopen_auto_closed_epic(&mut self) -> bool {
        if !self.is_auto_closed() {
            return false;
        }
        self.mode = StatusMode::Active(Status::Open);
        true
    }
}

type StatusColumns = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
);

pub(crate) async fn load_status(conn: &mut SqliteConnection, key: &TaskKey) -> Result<TaskStatus> {
    let row: Option<StatusColumns> = sqlx::query_as(
            "SELECT status, blocked_from_status, blocked_reason, closed_at, closed_reason, auto_closed FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
        )
        .bind(key.as_str())
        .fetch_optional(&mut *conn)
        .await?;
    let Some((status, blocked_from, blocked_reason, closed_at, closed_reason, auto_closed)) = row
    else {
        return Err(TasksError::DisappearedWhileWriting {
            key: key.to_string(),
        }
        .into());
    };
    TaskStatus::from_row(
        key,
        status,
        blocked_from,
        blocked_reason,
        closed_at,
        closed_reason,
        auto_closed,
    )
}

async fn live_status(conn: &mut SqliteConnection, key: &TaskKey) -> Result<Option<TaskStatus>> {
    let row: Option<StatusColumns> = sqlx::query_as(
            "SELECT status, blocked_from_status, blocked_reason, closed_at, closed_reason, auto_closed FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?) AND deleted_at IS NULL",
        )
        .bind(key.as_str())
        .fetch_optional(&mut *conn)
        .await?;
    let Some((status, blocked_from, blocked_reason, closed_at, closed_reason, auto_closed)) = row
    else {
        return Ok(None);
    };
    TaskStatus::from_row(
        key,
        status,
        blocked_from,
        blocked_reason,
        closed_at,
        closed_reason,
        auto_closed,
    )
    .map(Some)
}

pub(crate) async fn write_status(
    conn: &mut SqliteConnection,
    key: &TaskKey,
    status: &TaskStatus,
    now: &str,
) -> Result<()> {
    sqlx::query(
        "UPDATE tasks SET status = ?, blocked_from_status = ?, blocked_reason = ?, closed_at = ?, closed_reason = ?, auto_closed = ?, updated_at = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(status.status().as_str())
    .bind(status.blocked_from().map(Status::as_str))
    .bind(status.blocked_reason())
    .bind(status.closed_at())
    .bind(status.closed_reason())
    .bind(i64::from(status.auto_closed()))
    .bind(now)
    .bind(key.as_str())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub(crate) fn is_restorable_status(status: Status) -> bool {
    matches!(status, Status::Backlog | Status::Open | Status::InProgress)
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

async fn has_open_blocked_by(conn: &mut SqliteConnection, key: &str) -> Result<bool> {
    Ok(!list_open_blocked_by(conn, key).await?.is_empty())
}

async fn blocking_downstream(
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

async fn sync_blocking_status(
    conn: &mut SqliteConnection,
    keys: &[TaskKey],
    now: &str,
) -> Result<Vec<StatusShift>> {
    let mut shifts = Vec::new();
    for key in keys {
        let Some(mut status) = live_status(conn, key).await? else {
            continue;
        };
        if status.is_closed() {
            continue;
        }
        let from = status.status();
        let has_blocker = has_open_blocked_by(conn, key.as_str()).await?;
        let changed = if has_blocker {
            status.block_by_link()
        } else {
            status.release()
        };
        if !changed {
            continue;
        }
        write_status(conn, key, &status, now).await?;
        shifts.push(StatusShift {
            task_id: key.clone(),
            from,
            to: status.status(),
        });
    }
    Ok(shifts)
}

async fn auto_close_epic_if_complete(
    conn: &mut SqliteConnection,
    child: &TaskKey,
    now: &str,
) -> Result<Option<TaskKey>> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT (SELECT key FROM task_keys WHERE task_id = epic.id) FROM tasks child JOIN tasks epic ON epic.id = child.epic_id WHERE child.id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(child.as_str())
    .fetch_optional(&mut *conn)
    .await?;
    let Some((epic_key,)) = row else {
        return Ok(None);
    };
    let epic_key = TaskKey::from(epic_key);
    let mut status = load_status(&mut *conn, &epic_key).await?;
    if status.is_blocked() || status.is_closed() {
        return Ok(None);
    }
    let counts = count_epic_children_by_status(&mut *conn, &epic_key).await?;
    let total = counts.total();
    if total == 0 || total > counts.closed() {
        return Ok(None);
    }
    status.auto_close_as_epic(now);
    write_status(&mut *conn, &epic_key, &status, now).await?;
    Ok(Some(epic_key))
}

async fn reopen_auto_closed_epic(
    conn: &mut SqliteConnection,
    child: &TaskKey,
    now: &str,
) -> Result<Option<TaskKey>> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT (SELECT key FROM task_keys WHERE task_id = epic.id) FROM tasks child JOIN tasks epic ON epic.id = child.epic_id WHERE child.id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(child.as_str())
    .fetch_optional(&mut *conn)
    .await?;
    let Some((epic_key,)) = row else {
        return Ok(None);
    };
    let epic_key = TaskKey::from(epic_key);
    let mut status = load_status(&mut *conn, &epic_key).await?;
    if !status.reopen_auto_closed_epic() {
        return Ok(None);
    }
    write_status(&mut *conn, &epic_key, &status, now).await?;
    Ok(Some(epic_key))
}

pub(crate) enum EpicChange {
    CloseIfComplete(TaskKey),
    ReopenIfAutoClosed(TaskKey),
}

pub(crate) struct ReconcileOutcome {
    pub shifts: Vec<StatusShift>,
    pub closed_epic: Option<Task>,
    pub reopened_epic: Option<Task>,
}

pub(crate) async fn reconcile_status(
    conn: &mut SqliteConnection,
    roots: &[TaskKey],
    include_roots: bool,
    epic: Option<EpicChange>,
    now: &str,
) -> Result<ReconcileOutcome> {
    let mut shifts = Vec::new();
    let affected = blocking_downstream(conn, roots).await?;
    let targets: Vec<TaskKey> = if include_roots {
        affected
    } else {
        affected
            .into_iter()
            .filter(|key| !roots.contains(key))
            .collect()
    };
    shifts.extend(sync_blocking_status(conn, &targets, now).await?);

    let mut closed_epic = None;
    let mut reopened_epic = None;
    match epic {
        Some(EpicChange::CloseIfComplete(child)) => {
            if let Some(epic_key) = auto_close_epic_if_complete(conn, &child, now).await? {
                closed_epic = Some(read_task(&mut *conn, &epic_key).await?);
                let affected = blocking_downstream(conn, std::slice::from_ref(&epic_key)).await?;
                shifts.extend(sync_blocking_status(conn, &affected, now).await?);
            }
        }
        Some(EpicChange::ReopenIfAutoClosed(child)) => {
            if let Some(epic_key) = reopen_auto_closed_epic(conn, &child, now).await? {
                let affected = blocking_downstream(conn, std::slice::from_ref(&epic_key)).await?;
                shifts.extend(sync_blocking_status(conn, &affected, now).await?);
                reopened_epic = Some(read_task(&mut *conn, &epic_key).await?);
            }
        }
        None => {}
    }
    Ok(ReconcileOutcome {
        shifts,
        closed_epic,
        reopened_epic,
    })
}
