use super::{AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error("tag name is empty")]
    TagNameEmpty,
    #[error("tag name is too long: {length} characters, max {max}")]
    TagNameTooLong { length: usize, max: usize },
    #[error(
        "tag name must start with a-z or 0-9 and contain only ascii a-z, 0-9, dash or underscore: \"{name}\""
    )]
    TagNameInvalid { name: String },
    #[error("tag {name} disappeared during insert")]
    TagDisappearedDuringInsert { name: String },
    #[error("tag {name} already exists")]
    TagExists { name: String },
    #[error("scope name is required")]
    ScopeNameRequired,
    #[error("scope \"{name}\" already exists")]
    ScopeExists { name: String },
    #[error("scope {name} disappeared after insert")]
    ScopeDisappearedAfterInsert { name: String },
    #[error("scope {id} disappeared after update")]
    ScopeDisappearedAfterUpdate { id: String },
    #[error("project name is required")]
    ProjectNameRequired,
    #[error("Project prefix is required")]
    ProjectPrefixRequired,
    #[error(
        "Project prefix must be 1-6 uppercase letters or digits, optionally followed by -ARCHn"
    )]
    ProjectPrefixInvalid,
    #[error("Project prefix {prefix} is reserved for archived projects")]
    ProjectPrefixArchived { prefix: String },
    #[error("Project prefix {prefix} is reserved for plans")]
    ProjectPrefixReserved { prefix: String },
    #[error("Repository must be {max} characters or fewer")]
    RepositoryTooLong { max: usize },
    #[error("Repository must look like host/owner/name")]
    RepositoryInvalid,
    #[error("inbox cannot be archived")]
    InboxCannotBeArchived,
    #[error("inbox disappeared after unarchiving")]
    InboxDisappearedAfterUnarchiving,
    #[error("inbox disappeared after creating it")]
    InboxDisappearedAfterCreating,
    #[error("cannot create Inbox: prefix {prefix} is taken by project \"{name}\" ({id})")]
    InboxPrefixTaken {
        prefix: String,
        name: String,
        id: String,
    },
    #[error("project {id} disappeared after insert")]
    ProjectDisappearedAfterInsert { id: String },
    #[error("project {id} disappeared after update")]
    ProjectDisappearedAfterUpdate { id: String },
    #[error("project {id} has no repository")]
    ProjectHasNoRepository { id: String },
    #[error("project id, slug, prefix or repository already exists")]
    ProjectAlreadyExists,
    #[error("project repository already exists")]
    ProjectRepositoryAlreadyExists,
    #[error("repository {repo} already belongs to project \"{name}\" ({id})")]
    RepositoryBelongsToProject {
        repo: String,
        name: String,
        id: String,
    },
    #[error(
        "unknown assignee '{name}'. Existing assignees: {options} ({count} total). Add it with assignees_create {{name: \"{name}\"}}, then retry the call."
    )]
    AssigneeUnknown {
        name: String,
        options: String,
        count: usize,
    },
    #[error(
        "assignee '{name}' already exists as '{existing}'; use the existing name or assignees_rename"
    )]
    AssigneeExistsAs { name: String, existing: String },
    #[error("assignee '{name}' already exists as '{existing}'; pick another name")]
    AssigneeRenameExistsAs { name: String, existing: String },
    #[error("assignee '{name}' already exists")]
    AssigneeExists { name: String },
}

impl AppErrorDomain for WorkspaceError {
    fn kind(&self) -> AppErrorKind {
        match self {
            Self::TagNameEmpty
            | Self::TagNameTooLong { .. }
            | Self::TagNameInvalid { .. }
            | Self::ScopeNameRequired
            | Self::ProjectNameRequired
            | Self::ProjectPrefixRequired
            | Self::ProjectPrefixInvalid
            | Self::ProjectPrefixArchived { .. }
            | Self::ProjectPrefixReserved { .. }
            | Self::RepositoryTooLong { .. }
            | Self::RepositoryInvalid
            | Self::ProjectHasNoRepository { .. }
            | Self::InboxCannotBeArchived
            | Self::AssigneeUnknown { .. }
            | Self::AssigneeExistsAs { .. }
            | Self::AssigneeRenameExistsAs { .. }
            | Self::AssigneeExists { .. } => AppErrorKind::Validation,
            Self::TagExists { .. }
            | Self::ScopeExists { .. }
            | Self::ProjectAlreadyExists
            | Self::ProjectRepositoryAlreadyExists
            | Self::RepositoryBelongsToProject { .. } => AppErrorKind::Conflict,
            Self::TagDisappearedDuringInsert { .. }
            | Self::ScopeDisappearedAfterInsert { .. }
            | Self::ScopeDisappearedAfterUpdate { .. }
            | Self::InboxDisappearedAfterUnarchiving
            | Self::InboxDisappearedAfterCreating
            | Self::InboxPrefixTaken { .. }
            | Self::ProjectDisappearedAfterInsert { .. }
            | Self::ProjectDisappearedAfterUpdate { .. } => AppErrorKind::Unexpected,
        }
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
