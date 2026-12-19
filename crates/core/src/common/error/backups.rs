use super::{AppError, AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum BackupsError {
    #[error("the backup directory is not configured")]
    DirectoryNotConfigured,
    #[error("not a SQLite database: {path}")]
    NotSqlite { path: String },
    #[error("integrity check failed: {verdict}")]
    IntegrityCheckFailed { verdict: String },
    #[error("no migration history table, this is not a backup")]
    NoMigrationHistory,
    #[error("the snapshot comes from a newer version, deploy it first: {versions}")]
    NewerVersion { versions: String },
    #[error("another restore is already running")]
    RestoreAlreadyRunning,
    #[error("no free backup file name for {path}")]
    NoFreeFileName { path: String },
    #[error("{primary}; removing {path} failed: {cleanup}")]
    CleanupFailed {
        primary: Box<AppError>,
        path: String,
        cleanup: std::io::Error,
    },
    #[error("snapshot saved to {target} but temporary file {temporary} was not removed: {cleanup}")]
    TemporaryNotRemoved {
        target: String,
        temporary: String,
        cleanup: std::io::Error,
    },
    #[error("{primary}; cleanup failed: {cleanup}")]
    RestoreCleanupFailed {
        primary: Box<AppError>,
        cleanup: Box<AppError>,
    },
}

impl AppErrorDomain for BackupsError {
    fn kind(&self) -> AppErrorKind {
        match self {
            Self::DirectoryNotConfigured
            | Self::NotSqlite { .. }
            | Self::IntegrityCheckFailed { .. }
            | Self::NoMigrationHistory
            | Self::NewerVersion { .. } => AppErrorKind::Validation,
            Self::RestoreAlreadyRunning => AppErrorKind::Conflict,
            Self::NoFreeFileName { .. }
            | Self::CleanupFailed { .. }
            | Self::TemporaryNotRemoved { .. }
            | Self::RestoreCleanupFailed { .. } => AppErrorKind::Unexpected,
        }
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
