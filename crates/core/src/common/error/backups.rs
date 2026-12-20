use super::{AppError, AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum BackupsError {
    #[error("the backup directory is not configured")]
    DirectoryNotConfigured,
    #[error("not a SQLite database")]
    NotSqlite,
    #[error("integrity check failed: {verdict}")]
    IntegrityCheckFailed { verdict: String },
    #[error("no migration history table, this is not a backup")]
    NoMigrationHistory,
    #[error("the snapshot comes from a newer version, deploy it first: {versions}")]
    NewerVersion { versions: String },
    #[error("another restore is already running")]
    RestoreAlreadyRunning,
    #[error("no free backup file name for {name}")]
    NoFreeFileName { name: String },
    #[error("{primary}; removing the temporary file for {name} failed: {cleanup}")]
    CleanupFailed {
        primary: Box<AppError>,
        name: String,
        cleanup: std::io::Error,
    },
    #[error("snapshot {name} was saved but its temporary file was not removed: {cleanup}")]
    TemporaryNotRemoved {
        name: String,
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
            | Self::NotSqlite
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
