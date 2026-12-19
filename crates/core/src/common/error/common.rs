use super::{AppErrorDomain, AppErrorKind, ConflictReason, VersionedEntity};

#[derive(Debug, thiserror::Error)]
pub enum CommonError {
    #[error("assignee name is empty")]
    AssigneeNameEmpty,
    #[error("assignee name is too long: {length} characters, max {max}")]
    AssigneeNameTooLong { length: usize, max: usize },
    #[error("the {label} {value} is not a uuid")]
    NotUuid { label: &'static str, value: String },
    #[error(
        "Use the document id 'PREFIX-DOC-NUMBER' (e.g. 'BRUL-DOC-1'); '{value}' is not a document id."
    )]
    DocumentIdInvalid { value: String },
    #[error("Use the plan id 'PL-NUMBER' (e.g. 'PL-1'); '{key}' is not a plan id.")]
    PlanIdInvalid { key: String },
    #[error("a plan id must have a number")]
    PlanIdWithoutNumber,
    #[error("the plan number in '{id}' is too large")]
    PlanNumberTooLarge { id: String },
    #[error(
        "Use the full 'PREFIX-NUMBER' id (e.g. 'LOG-82'): a bare number is unique only inside a project."
    )]
    BareNumberNeedsFullId,
    #[error("prefix must be 1-6 uppercase letters or digits, optionally followed by -ARCHn")]
    PrefixInvalid,
    #[error("limit must be between 1 and {max}")]
    LimitOutOfRange { max: u32 },
    #[error("offset must be zero or positive")]
    OffsetNegative,
    #[error("{entity} changed since {expected}")]
    StaleVersion {
        entity: VersionedEntity,
        expected: String,
    },
    #[error("{source}")]
    DatabaseConflict { source: sqlx::Error },
}

impl AppErrorDomain for CommonError {
    fn kind(&self) -> AppErrorKind {
        match self {
            Self::StaleVersion { .. } | Self::DatabaseConflict { .. } => AppErrorKind::Conflict,
            Self::AssigneeNameEmpty
            | Self::AssigneeNameTooLong { .. }
            | Self::NotUuid { .. }
            | Self::DocumentIdInvalid { .. }
            | Self::PlanIdInvalid { .. }
            | Self::PlanIdWithoutNumber
            | Self::PlanNumberTooLarge { .. }
            | Self::BareNumberNeedsFullId
            | Self::PrefixInvalid
            | Self::LimitOutOfRange { .. }
            | Self::OffsetNegative => AppErrorKind::Validation,
        }
    }

    fn reason(&self) -> Option<ConflictReason> {
        match self {
            Self::StaleVersion { .. } => Some(ConflictReason::StaleVersion),
            _ => None,
        }
    }
}
