use std::fmt;

use super::{AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug)]
pub enum SourceOperation {
    Random,
    Migration,
    AuthMigration,
    HashPassword,
    ReadPasswordHash,
    PasswordHashUnavailable,
    PasswordTask,
    EncodeRedirectUris,
    DecodeRedirectUris,
    BuildSessionCookie,
    ParseTimestamp,
    ParseRole,
    BuildConsentUrl,
}

impl fmt::Display for SourceOperation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Random => "cannot generate a random value",
            Self::Migration => "migration failed",
            Self::AuthMigration => "auth migration failed",
            Self::HashPassword => "cannot hash password",
            Self::ReadPasswordHash => "invalid password hash",
            Self::PasswordHashUnavailable => "password hashing is unavailable",
            Self::PasswordTask => "password task failed",
            Self::EncodeRedirectUris => "cannot encode redirect_uris",
            Self::DecodeRedirectUris => "invalid stored redirect_uris",
            Self::BuildSessionCookie => "invalid session cookie",
            Self::ParseTimestamp => "cannot parse timestamp",
            Self::ParseRole => "invalid stored role",
            Self::BuildConsentUrl => "cannot build consent url",
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum UnexpectedError {
    #[error("{source}")]
    Database { source: sqlx::Error },
    #[error("{source}")]
    Io { source: std::io::Error },
    #[error("{source}")]
    Json { source: serde_json::Error },
    #[error("{operation}: {source}")]
    Source {
        operation: SourceOperation,
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    #[error("{entity} has unknown status {value}")]
    UnknownStatus { entity: String, value: String },
    #[error("{entity} has unknown priority {value}")]
    UnknownPriority { entity: String, value: String },
    #[error("unknown activity source: {raw}")]
    UnknownActivitySource { raw: String },
    #[error("unknown request status: {raw}")]
    UnknownRequestStatus { raw: String },
    #[error("document {id} has unknown kind {value}")]
    UnknownDocumentKind { id: String, value: String },
    #[error("document {id} has unknown status {value}")]
    UnknownDocumentStatus { id: String, value: String },
    #[error("plan {id} has unknown status {status}")]
    UnknownPlanStatus { id: String, status: String },
    #[error("invalid stored role: {detail}")]
    StoredRole { detail: String },
    #[error("fail after write")]
    InjectedWriteFailure,
}

impl AppErrorDomain for UnexpectedError {
    fn kind(&self) -> AppErrorKind {
        AppErrorKind::Unexpected
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
