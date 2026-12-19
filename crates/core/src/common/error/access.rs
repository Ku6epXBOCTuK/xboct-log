use super::{AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum AccessError {
    #[error("administrator access required")]
    AdministratorRequired,
    #[error("write access to project {project} is required")]
    ProjectWriteRequired { project: String },
    #[error("write access to at least one project is required")]
    AnyProjectWriteRequired,
}

impl AppErrorDomain for AccessError {
    fn kind(&self) -> AppErrorKind {
        AppErrorKind::Forbidden
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
