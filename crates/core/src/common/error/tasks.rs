use super::{AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum TasksError {
    #[error("task title is required")]
    TitleRequired,
    #[error("epics are flat: an epic cannot belong to another epic, leave epic_id unset")]
    EpicCannotBelongToEpic,
    #[error("blocked_reason is too long: {length} characters, max {max}")]
    BlockedReasonTooLong { length: usize, max: usize },
    #[error("blocked_reason is only allowed on a blocked task")]
    BlockedReasonOnActiveTask,
    #[error("invalid due date: {raw}")]
    InvalidDueDate { raw: String },
    #[error("code_path must be a relative path inside the repository")]
    CodePathNotRelative,
    #[error("code_symbol requires code_path")]
    CodeSymbolRequiresCodePath,
    #[error(
        "nothing to update: name at least one field or link next to task_id, e.g. {{task_id: 'LOG-254', status: 'in-progress'}}"
    )]
    NothingToUpdate,
    #[error("closed_reason '{reason}' requires status '{status}'")]
    ClosedReasonRequiresStatus { reason: String, status: String },
    #[error(
        "task {target} has open blocked_by [{ids}]; finish the blockers first with tasks_close (reason fixed) or tasks_update status 'done' before setting status to '{status}'"
    )]
    OpenBlockers {
        target: String,
        ids: String,
        status: String,
    },
    #[error("cannot demote an epic with {count} subtask(s): detach or move them first")]
    CannotDemoteEpicWithSubtasks { count: usize },
    #[error("task_ids needs at least one id")]
    TaskIdsRequired,
    #[error("task_ids takes at most 100 ids")]
    TaskIdsTooMany,
    #[error("search term '{term}' needs at least 3 characters")]
    SearchTermTooShort { term: String },
    #[error("q does not accept exact terms: use number_exact or id_exact")]
    QueryDoesNotAcceptExactTerms,
    #[error("number_exact needs at least one number")]
    NumberExactRequired,
    #[error("id_exact needs at least one id")]
    IdExactRequired,
    #[error("description_chars must be between 1 and 2000")]
    DescriptionCharsOutOfRange,
    #[error("comment body is required")]
    CommentBodyRequired,
    #[error("comment body is longer than {max} characters")]
    CommentBodyTooLong { max: usize },
    #[error("a task cannot {verb} itself")]
    SelfLink { verb: String },
    #[error("{link} cycle: {target} already {link} {source_key}")]
    LinkCycle {
        link: String,
        target: String,
        source_key: String,
    },
    #[error("task {target} is not deleted")]
    TaskNotDeleted { target: String },
    #[error("task id must be 'PREFIX-NUMBER' - no task {number} in the backlog")]
    TaskIdNotFound { number: i64 },
    #[error("task id must be 'PREFIX-NUMBER' - use {candidates}")]
    TaskIdCandidates { candidates: String },
    #[error("epic id must be 'PREFIX-NUMBER' - no epic {number} in project {project_id}")]
    EpicIdNotFound { number: i64, project_id: String },
    #[error("epic id must be 'PREFIX-NUMBER' - use {candidates}")]
    EpicIdCandidates { candidates: String },
    #[error("a task cannot be its own epic")]
    TaskIsOwnEpic,
    #[error("{key} is not an epic")]
    NotAnEpic { key: String },
    #[error("epic must belong to the same project")]
    EpicProjectMismatch,
    #[error("setting this epic would create a cycle")]
    EpicCycle,
    #[error("scope must belong to the same project")]
    ScopeProjectMismatch,
    #[error("scope is null, scope_id is {id}")]
    ScopeNullWithId { id: i64 },
    #[error(
        "scope name is empty: pass null to clear the scope, or the name of a scope of the project"
    )]
    ScopeNameEmptyInstruction,
    #[error("unknown scope \"{name}\" in project {project_id}. {choices}")]
    UnknownScope {
        name: String,
        project_id: String,
        choices: String,
    },
    #[error("scope and scope_id disagree: scope \"{name}\" is scope {id}, scope_id is {explicit}")]
    ScopeIdDisagrees {
        name: String,
        id: i64,
        explicit: i64,
    },
    #[error("{source}")]
    InvalidNumber { source: std::num::ParseIntError },
    #[error("no {link} link between {source_key} and {target}")]
    LinkNotFound {
        link: String,
        source_key: String,
        target: String,
    },
    #[error("task {key} disappeared while reading")]
    DisappearedWhileReading { key: String },
    #[error("task {key} disappeared while writing")]
    DisappearedWhileWriting { key: String },
}

impl AppErrorDomain for TasksError {
    fn kind(&self) -> AppErrorKind {
        match self {
            Self::TitleRequired
            | Self::EpicCannotBelongToEpic
            | Self::BlockedReasonTooLong { .. }
            | Self::BlockedReasonOnActiveTask
            | Self::InvalidDueDate { .. }
            | Self::CodePathNotRelative
            | Self::CodeSymbolRequiresCodePath
            | Self::NothingToUpdate
            | Self::ClosedReasonRequiresStatus { .. }
            | Self::OpenBlockers { .. }
            | Self::CannotDemoteEpicWithSubtasks { .. }
            | Self::TaskIdsRequired
            | Self::TaskIdsTooMany
            | Self::SearchTermTooShort { .. }
            | Self::QueryDoesNotAcceptExactTerms
            | Self::NumberExactRequired
            | Self::IdExactRequired
            | Self::DescriptionCharsOutOfRange
            | Self::CommentBodyRequired
            | Self::CommentBodyTooLong { .. }
            | Self::SelfLink { .. }
            | Self::TaskIdNotFound { .. }
            | Self::TaskIdCandidates { .. }
            | Self::EpicIdNotFound { .. }
            | Self::EpicIdCandidates { .. }
            | Self::TaskIsOwnEpic
            | Self::NotAnEpic { .. }
            | Self::EpicProjectMismatch
            | Self::EpicCycle
            | Self::ScopeProjectMismatch
            | Self::ScopeNullWithId { .. }
            | Self::ScopeNameEmptyInstruction
            | Self::UnknownScope { .. }
            | Self::ScopeIdDisagrees { .. }
            | Self::InvalidNumber { .. } => AppErrorKind::Validation,
            Self::LinkCycle { .. } | Self::TaskNotDeleted { .. } => AppErrorKind::Conflict,
            Self::LinkNotFound { .. } => AppErrorKind::NotFound,
            Self::DisappearedWhileReading { .. } | Self::DisappearedWhileWriting { .. } => {
                AppErrorKind::Unexpected
            }
        }
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
