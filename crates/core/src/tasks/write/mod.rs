use std::collections::{HashSet, VecDeque};

use schemars::JsonSchema;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::ids::{AssigneeName, CommentId, ProjectId, ScopeId, TagName, TaskKey, TaskUuid};
use crate::{AppError, Db, Overlay, PatchField, Result};

use super::model::{
    Change, Closed, ClosedReason, Created, Deleted, Estimate, Priority, ReleasedLink, Status, Task,
    TaskField, Updated,
};
use super::resolve::{resolve_epic_id, resolve_scope_ref};
use super::sql::{count_epic_children_by_status, task_by_key};

pub use crate::BLOCKED_REASON_MAX_LENGTH;
const REVISION_MERGE_MS: i64 = 30 * 60_000;

fn deserialize_new_assignee<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Option<AssigneeName>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Option::<Option<String>>::deserialize(deserializer)?;
    Ok(match raw {
        None => None,
        Some(None) => Some(None),
        Some(Some(value)) if value.trim().is_empty() => Some(None),
        Some(Some(value)) => Some(Some(
            AssigneeName::parse(&value).map_err(serde::de::Error::custom)?,
        )),
    })
}

fn deserialize_assignee_patch<'de, D>(
    deserializer: D,
) -> std::result::Result<PatchField<AssigneeName>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Option::<String>::deserialize(deserializer)?;
    let Some(raw) = raw else {
        return Ok(PatchField::Null);
    };
    let value = raw.trim();
    if value.is_empty() {
        return Ok(PatchField::Null);
    }
    Ok(PatchField::Value(
        AssigneeName::parse(value).map_err(serde::de::Error::custom)?,
    ))
}

#[derive(Debug, Clone, Deserialize, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NewTask {
    pub project_id: ProjectId,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<Status>,
    #[serde(default)]
    pub priority: Option<Priority>,
    #[serde(default)]
    pub is_epic: Option<bool>,
    #[schemars(
        description = "Epic id in the full 'PREFIX-NUMBER' form (e.g. 'LOG-5'); a bare number such as '5' is unique only inside a project. The epic belongs to the same project as the task. Epics are flat: only a non-epic task carries epic_id, and an epic itself never has one."
    )]
    #[serde(default)]
    pub epic_id: Option<Option<TaskKey>>,
    #[schemars(
        description = "Scope id; it must belong to the same project as the task. Prefer scope (the name) when you know it; scopes_list {project_id} lists the ids."
    )]
    #[serde(default)]
    pub scope_id: Option<Option<ScopeId>>,
    #[schemars(
        description = "Scope name inside the task's project, e.g. 'ui'. Prefer it over scope_id when you know the name: it is matched case-insensitively, and an unknown name fails with the list of the project's scopes instead of creating one. Passing both scope and scope_id is allowed only when they name the same scope."
    )]
    #[serde(default)]
    pub scope: Option<Option<String>>,
    #[schemars(
        description = crate::RULE_CODE_REF
    )]
    #[serde(default)]
    pub code_path: Option<Option<String>>,
    #[schemars(
        description = crate::RULE_CODE_REF
    )]
    #[serde(default)]
    pub code_symbol: Option<Option<String>>,
    #[schemars(
        description = crate::TAGS_CREATE_DESCRIPTION
    )]
    #[serde(default)]
    pub tags: Option<Vec<TagName>>,
    #[schemars(
        description = "Size of the task. Allowed values are in the tool schema. null leaves the task without an estimate."
    )]
    #[serde(default)]
    pub estimate: Option<Option<Estimate>>,
    #[schemars(
        description = crate::ASSIGNEES_CREATE_DESCRIPTION
    )]
    #[serde(default, deserialize_with = "deserialize_new_assignee")]
    pub assignee: Option<Option<AssigneeName>>,
    #[schemars(
        description = "Due date of the task as YYYY-MM-DD; a full ISO timestamp is accepted and cut to the day. null leaves the task without a due date."
    )]
    #[serde(default)]
    pub due_at: Option<Option<String>>,
    #[schemars(
        description = "Why the task is blocked, one line of free text. Use it when the blocker is outside the tracker (waiting for a release, an answer, an access). Only allowed on a task with status 'blocked'; null clears it."
    )]
    #[serde(default)]
    pub blocked_reason: Option<Option<String>>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskPatch {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<Status>,
    #[serde(default)]
    pub priority: Option<Priority>,
    #[serde(default)]
    pub is_epic: Option<bool>,
    #[schemars(
        description = "Epic id in the full 'PREFIX-NUMBER' form (e.g. 'LOG-5'); a bare number such as '5' is unique only inside a project. The epic belongs to the same project as the task. Epics are flat: only a non-epic task carries epic_id, and an epic itself never has one."
    )]
    #[serde(default)]
    pub epic_id: PatchField<TaskKey>,
    #[schemars(
        description = "Scope id; it must belong to the same project as the task. Prefer scope (the name) when you know it. null clears the scope."
    )]
    #[serde(default)]
    pub scope_id: PatchField<ScopeId>,
    #[schemars(
        description = "Scope name inside the task's project, e.g. 'ui'; matched case-insensitively. null clears the scope. Prefer it over scope_id when you know the name; passing both is allowed only when they name the same scope."
    )]
    #[serde(default)]
    pub scope: PatchField<String>,
    #[schemars(
        description = crate::RULE_CODE_REF
    )]
    #[serde(default)]
    pub code_path: PatchField<String>,
    #[schemars(
        description = crate::RULE_CODE_REF
    )]
    #[serde(default)]
    pub code_symbol: PatchField<String>,
    #[schemars(
        description = crate::TAGS_UPDATE_DESCRIPTION
    )]
    #[serde(default)]
    pub tags: Option<Vec<TagName>>,
    #[schemars(
        description = "Size of the task. Allowed values are in the tool schema. null clears the estimate."
    )]
    #[serde(default)]
    pub estimate: PatchField<Estimate>,
    #[schemars(
        description = crate::ASSIGNEES_UPDATE_DESCRIPTION
    )]
    #[serde(default, deserialize_with = "deserialize_assignee_patch")]
    pub assignee: PatchField<AssigneeName>,
    #[schemars(
        description = "Due date of the task as YYYY-MM-DD; a full ISO timestamp is accepted and cut to the day. null clears the due date."
    )]
    #[serde(default)]
    pub due_at: PatchField<String>,
    #[schemars(
        description = "Why the task is blocked, one line of free text. Use it when the blocker is outside the tracker (waiting for a release, an answer, an access). Only allowed on a task with status 'blocked'; null clears it."
    )]
    #[serde(default)]
    pub blocked_reason: PatchField<String>,
    #[schemars(
        description = "Reason for closing; maps to status 'done' ('fixed') or 'cancelled' (other reasons). It must match an explicit status; without a status it sets the closed status. null clears the reason."
    )]
    #[serde(default)]
    pub closed_reason: PatchField<ClosedReason>,
}

impl TaskPatch {
    fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.description.is_none()
            && self.status.is_none()
            && self.priority.is_none()
            && self.is_epic.is_none()
            && !self.epic_id.is_set()
            && !self.scope_id.is_set()
            && !self.scope.is_set()
            && !self.code_path.is_set()
            && !self.code_symbol.is_set()
            && self.tags.is_none()
            && !self.estimate.is_set()
            && !self.assignee.is_set()
            && !self.due_at.is_set()
            && !self.blocked_reason.is_set()
            && !self.closed_reason.is_set()
    }
}

impl Overlay for TaskPatch {
    fn overlay(self, top: Self) -> Self {
        Self {
            title: top.title.or(self.title),
            description: top.description.or(self.description),
            status: top.status.or(self.status),
            priority: top.priority.or(self.priority),
            is_epic: top.is_epic.or(self.is_epic),
            epic_id: self.epic_id.overlay(top.epic_id),
            scope_id: self.scope_id.overlay(top.scope_id),
            scope: self.scope.overlay(top.scope),
            code_path: self.code_path.overlay(top.code_path),
            code_symbol: self.code_symbol.overlay(top.code_symbol),
            tags: top.tags.or(self.tags),
            estimate: self.estimate.overlay(top.estimate),
            assignee: self.assignee.overlay(top.assignee),
            due_at: self.due_at.overlay(top.due_at),
            blocked_reason: self.blocked_reason.overlay(top.blocked_reason),
            closed_reason: self.closed_reason.overlay(top.closed_reason),
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UpdateOutcome {
    pub task: Task,
    pub changes: Vec<Change>,
    pub released: Vec<ReleasedLink>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_epic: Option<Task>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reopened_epic: Option<Task>,
}

pub fn empty_to_null(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

pub fn normalize_code_ref(
    path: Option<&str>,
    symbol: Option<&str>,
) -> Result<(Option<String>, Option<String>)> {
    let path = empty_to_null(path);
    let symbol = empty_to_null(symbol);
    if let Some(path) = &path {
        if path.starts_with('/')
            || path
                .split('/')
                .any(|part| part == ".." || part.contains('\\') || part.contains(':'))
        {
            return Err(AppError::validation(
                "code_path must be a relative path inside the repository",
            ));
        }
    } else if symbol.is_some() {
        return Err(AppError::validation("code_symbol requires code_path"));
    }
    Ok((path, symbol))
}

pub fn normalize_tags(tags: Option<&[TagName]>) -> Vec<TagName> {
    let mut normalized: Vec<TagName> = Vec::new();
    for tag in tags.unwrap_or_default() {
        let tag = TagName::normalized(tag.as_str());
        if !normalized.iter().any(|known| known == &tag) {
            normalized.push(tag);
        }
    }
    normalized
}

pub use crate::common::now_iso;

fn change(field: TaskField, from: Value, to: Value) -> Change {
    Change { field, from, to }
}

async fn project_prefix(db: &Db, project_id: &str) -> Result<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT prefix FROM projects WHERE id = ?")
        .bind(project_id)
        .fetch_optional(db.pool())
        .await?;
    Ok(row.map(|(prefix,)| prefix))
}

pub async fn record_revision(
    connection: &mut sqlx::SqliteConnection,
    task_id: &TaskKey,
    field: &str,
    ref_id: Option<&CommentId>,
    body: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<()> {
    let latest: Option<(String,)> = sqlx::query_as(
        "SELECT created_at FROM task_revisions WHERE task_id = (SELECT task_id FROM task_keys WHERE key = ?) AND field = ? AND ref_id IS ? ORDER BY id DESC LIMIT 1",
    )
    .bind(task_id.as_str())
    .bind(field)
    .bind(ref_id.map(CommentId::as_str))
    .fetch_optional(&mut *connection)
    .await?;
    if let Some((created_at,)) = latest
        && let Ok(created) = chrono::DateTime::parse_from_rfc3339(&created_at)
    {
        let elapsed = now.timestamp_millis() - created.timestamp_millis();
        if (0..REVISION_MERGE_MS).contains(&elapsed) {
            return Ok(());
        }
    }
    sqlx::query(
        "INSERT INTO task_revisions (task_id, field, ref_id, body, created_at) VALUES ((SELECT task_id FROM task_keys WHERE key = ?), ?, ?, ?, ?)",
    )
    .bind(task_id.as_str())
    .bind(field)
    .bind(ref_id.map(CommentId::as_str))
    .bind(body)
    .bind(now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    .execute(&mut *connection)
    .await?;
    Ok(())
}

pub async fn warnings_for(db: &Db, task: &Task) -> Result<Vec<String>> {
    let mut warnings = Vec::new();
    if task.status == Status::Blocked && task.blocked_by.is_empty() && task.blocked_reason.is_none()
    {
        warnings.push(
            "task is blocked with no blocker task and no blocked_reason: say what or who it waits for, or add a blocker"
                .to_string(),
        );
    }
    if task.is_epic && task.status.is_closed() {
        let counts = count_epic_children_by_status(db, task.id.as_str()).await?;
        let total = counts.get("total").copied().unwrap_or(0);
        let done = counts.get("done").copied().unwrap_or(0);
        let cancelled = counts.get("cancelled").copied().unwrap_or(0);
        let open = total - done - cancelled;
        if open > 0 {
            warnings.push(format!(
                "epic is {} while {open} of {total} subtasks are still open: close them too or reopen the epic",
                task.status.as_str()
            ));
        }
    }
    Ok(warnings)
}

async fn read_task(db: &Db, key: &TaskKey) -> Result<Task> {
    task_by_key(db, key.as_str())
        .await?
        .ok_or_else(|| AppError::unexpected(format!("task {key} disappeared while writing")))
}

mod create;
mod fields;
mod lifecycle;
mod status;
mod update;
pub use create::{PreparedTask, create_task, prepare_task};
pub(crate) use fields::{NormalizedTaskFields, TaskColumns, TaskFieldValues};
pub use lifecycle::{
    close_task, close_task_detailed, delete_task, move_task, restore_task, update_task,
};
pub(crate) use status::*;
pub use update::update_task_detailed;
