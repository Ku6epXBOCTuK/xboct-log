use super::{AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum ActivityError {
    #[error("the scope id {raw} is not a number")]
    ScopeIdNotNumber { raw: String },
}

impl AppErrorDomain for ActivityError {
    fn kind(&self) -> AppErrorKind {
        AppErrorKind::Validation
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
