use super::{AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum DocumentsError {
    #[error("document title is required")]
    TitleRequired,
}

impl AppErrorDomain for DocumentsError {
    fn kind(&self) -> AppErrorKind {
        AppErrorKind::Validation
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
