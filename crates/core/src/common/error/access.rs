use super::{AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum AccessError {
    #[error("administrator access required")]
    AdministratorRequired,
    #[error("write access to project {project} is required")]
    ProjectWriteRequired { project: String },
    #[error("write access to at least one project is required")]
    AnyProjectWriteRequired,
    #[error("a webhook token cannot call this operation")]
    WebhookOperationForbidden,
    #[error("the remote does not match the project repository")]
    WebhookRepositoryMismatch,
}

impl AppErrorDomain for AccessError {
    fn kind(&self) -> AppErrorKind {
        AppErrorKind::Forbidden
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
