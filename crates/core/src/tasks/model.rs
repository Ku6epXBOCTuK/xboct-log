use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use crate::common::{PlanRef, Status};
use crate::ids::{AssigneeName, PlanId, ProjectId, ScopeId, Seq, TagName, TaskKey};
use crate::{Attachment, Result};

use super::write::LinkMutation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Priority {
    Low,
    Medium,
    High,
    Critical,
}

impl Priority {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Critical];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    pub fn rank(self) -> i64 {
        match self {
            Self::Low => 3,
            Self::Medium => 2,
            Self::High => 1,
            Self::Critical => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Estimate {
    #[serde(rename = "S")]
    Small,
    #[serde(rename = "M")]
    Medium,
    #[serde(rename = "L")]
    Large,
    #[serde(rename = "XL")]
    ExtraLarge,
}

impl Estimate {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Small => "S",
            Self::Medium => "M",
            Self::Large => "L",
            Self::ExtraLarge => "XL",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "S" => Some(Self::Small),
            "M" => Some(Self::Medium),
            "L" => Some(Self::Large),
            "XL" => Some(Self::ExtraLarge),
            _ => None,
        }
    }
}

impl Priority {
    pub fn from_db(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|priority| priority.as_str() == value)
    }

    pub fn parse_db(value: &str, entity: &str) -> Result<Self> {
        Self::from_db(value).ok_or_else(|| {
            crate::UnexpectedError::UnknownPriority {
                entity: entity.to_string(),
                value: value.to_string(),
            }
            .into()
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ClosedReason {
    Fixed,
    Wontfix,
    Obsolete,
    Duplicate,
    NotReproduced,
}

impl ClosedReason {
    pub const ALL: [Self; 5] = [
        Self::Fixed,
        Self::Wontfix,
        Self::Obsolete,
        Self::Duplicate,
        Self::NotReproduced,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Wontfix => "wontfix",
            Self::Obsolete => "obsolete",
            Self::Duplicate => "duplicate",
            Self::NotReproduced => "not-reproduced",
        }
    }

    pub fn status(self) -> Status {
        match self {
            Self::Fixed => Status::Done,
            _ => Status::Cancelled,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub struct ChildrenCounts {
    backlog: i64,
    open: i64,
    in_progress: i64,
    blocked: i64,
    done: i64,
    cancelled: i64,
    total: i64,
}

impl ChildrenCounts {
    pub fn get(self, status: Status) -> i64 {
        match status {
            Status::Backlog => self.backlog,
            Status::Open => self.open,
            Status::InProgress => self.in_progress,
            Status::Blocked => self.blocked,
            Status::Done => self.done,
            Status::Cancelled => self.cancelled,
        }
    }

    pub fn total(self) -> i64 {
        self.total
    }

    pub fn closed(self) -> i64 {
        self.done + self.cancelled
    }
}

impl<'de> Deserialize<'de> for ChildrenCounts {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let values = BTreeMap::<String, i64>::deserialize(deserializer)?;
        let counts = values
            .into_iter()
            .filter_map(|(name, count)| Status::from_db(&name).map(|status| (status, count)))
            .collect();
        Ok(counts)
    }
}

impl FromIterator<(Status, i64)> for ChildrenCounts {
    fn from_iter<T: IntoIterator<Item = (Status, i64)>>(iter: T) -> Self {
        let mut counts = Self::default();
        for (status, count) in iter {
            match status {
                Status::Backlog => counts.backlog += count,
                Status::Open => counts.open += count,
                Status::InProgress => counts.in_progress += count,
                Status::Blocked => counts.blocked += count,
                Status::Done => counts.done += count,
                Status::Cancelled => counts.cancelled += count,
            }
        }
        counts.total = counts.backlog
            + counts.open
            + counts.in_progress
            + counts.blocked
            + counts.done
            + counts.cancelled;
        counts
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, JsonSchema)]
pub struct Task {
    pub id: TaskKey,
    pub project_id: ProjectId,
    pub number: Seq,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub status: Status,
    pub priority: Priority,
    pub is_epic: bool,
    pub epic_id: Option<TaskKey>,
    pub scope_id: Option<ScopeId>,
    pub code_path: Option<String>,
    pub code_symbol: Option<String>,
    pub tags: Vec<TagName>,
    pub estimate: Option<Estimate>,
    pub assignee: Option<AssigneeName>,
    pub due_at: Option<String>,
    pub attachments_count: i64,
    pub created_at: String,
    pub updated_at: String,
    pub closed_at: Option<String>,
    pub closed_reason: Option<String>,
    pub blocked_reason: Option<String>,
    pub deleted_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_description: Option<String>,
    pub blocked_by: Vec<TaskKey>,
    pub blocks: Vec<TaskKey>,
    pub relates_to: Vec<TaskKey>,
    pub duplicates: Vec<TaskKey>,
    pub duplicated_by: Vec<TaskKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children_counts: Option<ChildrenCounts>,
    pub plan_ids: Vec<PlanId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_names: Option<Vec<PlanRef>>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TaskView {
    pub id: TaskKey,
    pub project_id: ProjectId,
    pub number: Seq,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_epic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub epic_id: Option<TaskKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope_id: Option<ScopeId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code_symbol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<TagName>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimate: Option<Estimate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee: Option<AssigneeName>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_by: Option<Vec<TaskKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Vec<TaskKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relates_to: Option<Vec<TaskKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duplicates: Option<Vec<TaskKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duplicated_by: Option<Vec<TaskKey>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children_counts: Option<ChildrenCounts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_ids: Option<Vec<PlanId>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_names: Option<Vec<PlanRef>>,
}

impl From<Task> for TaskView {
    fn from(task: Task) -> Self {
        Self {
            id: task.id,
            project_id: task.project_id,
            number: task.number,
            title: Some(task.title),
            description: task.description,
            status: Some(task.status),
            priority: Some(task.priority),
            is_epic: Some(task.is_epic),
            epic_id: task.epic_id,
            scope_id: task.scope_id,
            code_path: task.code_path,
            code_symbol: task.code_symbol,
            tags: Some(task.tags),
            estimate: task.estimate,
            assignee: task.assignee,
            due_at: task.due_at,
            attachments_count: Some(task.attachments_count),
            created_at: Some(task.created_at),
            updated_at: Some(task.updated_at),
            closed_at: task.closed_at,
            closed_reason: task.closed_reason,
            blocked_reason: task.blocked_reason,
            deleted_at: task.deleted_at,
            project_name: task.project_name,
            scope_name: task.scope_name,
            short_description: task.short_description,
            blocked_by: Some(task.blocked_by),
            blocks: Some(task.blocks),
            relates_to: Some(task.relates_to),
            duplicates: Some(task.duplicates),
            duplicated_by: Some(task.duplicated_by),
            children_counts: task.children_counts,
            plan_ids: Some(task.plan_ids),
            plan_names: task.plan_names,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum TaskListEntry {
    Full(Task),
    Projected(TaskView),
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[schemars(description = crate::RULE_PAGINATION)]
pub struct TaskList {
    pub items: Vec<TaskListEntry>,
    pub total: i64,
    pub offset: i64,
    pub size: usize,
    pub page_size: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_offset: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename_all = "snake_case")]
pub enum TaskField {
    Title,
    Description,
    Status,
    Priority,
    IsEpic,
    EpicId,
    ScopeId,
    CodePath,
    CodeSymbol,
    Tags,
    Estimate,
    Assignee,
    DueAt,
    ClosedAt,
    ClosedReason,
    BlockedReason,
    BlockedBy,
    RelatesTo,
    Duplicates,
    DeletedAt,
}

impl TaskField {
    pub const ALL: &[Self] = &[
        Self::Title,
        Self::Description,
        Self::Status,
        Self::Priority,
        Self::IsEpic,
        Self::EpicId,
        Self::ScopeId,
        Self::CodePath,
        Self::CodeSymbol,
        Self::Tags,
        Self::Estimate,
        Self::Assignee,
        Self::DueAt,
        Self::ClosedAt,
        Self::ClosedReason,
        Self::BlockedReason,
        Self::BlockedBy,
        Self::RelatesTo,
        Self::Duplicates,
        Self::DeletedAt,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Description => "description",
            Self::Status => "status",
            Self::Priority => "priority",
            Self::IsEpic => "is_epic",
            Self::EpicId => "epic_id",
            Self::ScopeId => "scope_id",
            Self::CodePath => "code_path",
            Self::CodeSymbol => "code_symbol",
            Self::Tags => "tags",
            Self::Estimate => "estimate",
            Self::Assignee => "assignee",
            Self::DueAt => "due_at",
            Self::ClosedAt => "closed_at",
            Self::ClosedReason => "closed_reason",
            Self::BlockedReason => "blocked_reason",
            Self::BlockedBy => "blocked_by",
            Self::RelatesTo => "relates_to",
            Self::Duplicates => "duplicates",
            Self::DeletedAt => "deleted_at",
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct FieldDelta {
    pub field: TaskField,
    pub from: Value,
    pub to: Value,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ReleasedLink {
    pub task_id: TaskKey,
    pub changes: Vec<FieldDelta>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
pub struct Created {
    #[serde(flatten)]
    pub task: Task,
    pub attachments: Vec<Attachment>,
    pub links: Vec<LinkMutation>,
    pub warnings: Vec<String>,
    #[serde(skip)]
    #[schemars(skip)]
    pub released: Vec<ReleasedLink>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Updated {
    #[serde(flatten)]
    pub task: Task,
    pub changes: Vec<FieldDelta>,
    pub released: Vec<ReleasedLink>,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_epic: Option<Task>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reopened_epic: Option<Task>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Closed {
    #[serde(flatten)]
    pub task: Task,
    pub changes: Vec<FieldDelta>,
    pub released: Vec<ReleasedLink>,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_epic: Option<Task>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Deleted {
    pub id: TaskKey,
    pub deleted_at: String,
    pub changes: Vec<FieldDelta>,
    pub released: Vec<ReleasedLink>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_epic: Option<Task>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Linked {
    #[serde(flatten)]
    pub task: Task,
    pub changes: Vec<FieldDelta>,
    pub released: Vec<ReleasedLink>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct EpicSummary {
    pub id: TaskKey,
    pub project_id: ProjectId,
    pub title: String,
    pub status: Status,
    pub children_counts: ChildrenCounts,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TaskStats {
    pub tasks: BTreeMap<Status, i64>,
    pub epics: Vec<EpicSummary>,
}

#[derive(Debug, Clone, Default)]
pub struct BlockingInfo {
    pub blocked_by: Vec<TaskKey>,
    pub blocks: Vec<TaskKey>,
    pub relates_to: Vec<TaskKey>,
    pub duplicates: Vec<TaskKey>,
    pub duplicated_by: Vec<TaskKey>,
}

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct TaskRow {
    pub project_prefix: String,
    pub project_id: String,
    pub number: i64,
    pub title: String,
    pub description: String,
    pub status: String,
    pub priority: String,
    pub is_epic: i64,
    pub scope_id: Option<i64>,
    pub code_path: Option<String>,
    pub code_symbol: Option<String>,
    pub estimate: Option<String>,
    pub assignee: Option<String>,
    pub due_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub closed_at: Option<String>,
    pub closed_reason: Option<String>,
    pub blocked_reason: Option<String>,
    pub deleted_at: Option<String>,
    pub epic_key: Option<String>,
    pub attachments_count: i64,
    pub project_name: Option<String>,
    pub scope_name: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_view_schema_keeps_every_property_but_requires_only_identity() {
        let task = serde_json::to_value(schemars::schema_for!(Task)).unwrap();
        let view = serde_json::to_value(schemars::schema_for!(TaskView)).unwrap();

        let mut task_properties: Vec<&str> = task["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut view_properties: Vec<&str> = view["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        task_properties.sort_unstable();
        view_properties.sort_unstable();
        assert_eq!(task_properties, view_properties);

        let mut required: Vec<&str> = view["required"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect();
        required.sort_unstable();
        assert_eq!(required, ["id", "number", "project_id"]);
    }

    #[test]
    fn parse_db_rejects_unknown_priority_with_context() {
        for priority in Priority::ALL {
            assert_eq!(
                Priority::parse_db(priority.as_str(), "task LOG-1").unwrap(),
                priority
            );
        }
        let error = Priority::parse_db("ultra", "task LOG-1").unwrap_err();
        assert_eq!(error.kind(), crate::AppErrorKind::Unexpected);
        assert!(
            error
                .message()
                .contains("task LOG-1 has unknown priority ultra")
        );
    }
}
