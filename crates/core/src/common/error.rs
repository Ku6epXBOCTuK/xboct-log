use std::fmt;

use libsqlite3_sys::{SQLITE_BUSY, SQLITE_CONSTRAINT_TRIGGER, SQLITE_LOCKED};
use schemars::JsonSchema;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConflictReason {
    StaleVersion,
}

impl ConflictReason {
    pub const ALL: [Self; 1] = [Self::StaleVersion];

    pub fn key(self) -> &'static str {
        match self {
            Self::StaleVersion => "StaleVersion",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::StaleVersion => "stale_version",
        }
    }
}

pub trait MissingEntity: fmt::Display {
    const ENTITY: &'static str;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    message: String,
}

impl Missing {
    pub fn new<T: MissingEntity>(id: &T) -> Self {
        Self::render(id, None)
    }

    pub fn with_hint<T: MissingEntity>(id: &T, hint: impl Into<String>) -> Self {
        Self::render(id, Some(hint.into()))
    }

    fn render<T: MissingEntity>(id: &T, hint: Option<String>) -> Self {
        let suffix = hint.map(|hint| format!(" - {hint}")).unwrap_or_default();
        Self {
            message: format!("{} {id} not found{suffix}", T::ENTITY),
        }
    }

    fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Missing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotFound {
    Missing(Missing),
    Message(String),
}

impl NotFound {
    fn message(&self) -> &str {
        match self {
            Self::Missing(missing) => missing.message(),
            Self::Message(message) => message,
        }
    }
}

impl fmt::Display for NotFound {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    NotFound(NotFound),
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    Unauthorized(String),
    #[error("{0}")]
    RateLimited(String),
    #[error("{message}")]
    Conflict {
        message: String,
        reason: Option<ConflictReason>,
    },
    #[error("{0}")]
    Unexpected(String),
    #[error("{message}")]
    Context {
        kind: AppErrorKind,
        message: String,
        context: Vec<(String, String)>,
    },
}

impl AppError {
    pub fn kind(&self) -> AppErrorKind {
        match self {
            Self::Validation(_) => AppErrorKind::Validation,
            Self::NotFound(_) => AppErrorKind::NotFound,
            Self::Forbidden(_) => AppErrorKind::Forbidden,
            Self::Unauthorized(_) => AppErrorKind::Unauthorized,
            Self::RateLimited(_) => AppErrorKind::RateLimited,
            Self::Conflict { .. } => AppErrorKind::Conflict,
            Self::Unexpected(_) => AppErrorKind::Unexpected,
            Self::Context { kind, .. } => *kind,
        }
    }

    pub fn status(&self) -> ErrorStatus {
        match self.kind() {
            AppErrorKind::Validation => ErrorStatus::BadRequest,
            AppErrorKind::NotFound => ErrorStatus::NotFound,
            AppErrorKind::Forbidden => ErrorStatus::Forbidden,
            AppErrorKind::Unauthorized => ErrorStatus::Unauthorized,
            AppErrorKind::RateLimited => ErrorStatus::TooManyRequests,
            AppErrorKind::Conflict => ErrorStatus::Conflict,
            AppErrorKind::Unexpected => ErrorStatus::Internal,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::NotFound(not_found) => not_found.message(),
            Self::Validation(message)
            | Self::Forbidden(message)
            | Self::Unauthorized(message)
            | Self::RateLimited(message)
            | Self::Unexpected(message)
            | Self::Conflict { message, .. }
            | Self::Context { message, .. } => message,
        }
    }

    pub fn reason(&self) -> Option<ConflictReason> {
        match self {
            Self::Conflict { reason, .. } => *reason,
            _ => None,
        }
    }

    pub fn with_context(
        kind: AppErrorKind,
        message: impl Into<String>,
        context: Vec<(String, String)>,
    ) -> Self {
        Self::Context {
            kind,
            message: message.into(),
            context,
        }
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(NotFound::Message(message.into()))
    }

    pub fn missing<T: MissingEntity>(id: &T) -> Self {
        Self::NotFound(NotFound::Missing(Missing::new(id)))
    }

    pub fn missing_with_hint<T: MissingEntity>(id: &T, hint: impl Into<String>) -> Self {
        Self::NotFound(NotFound::Missing(Missing::with_hint(id, hint)))
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::Forbidden(message.into())
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::Unauthorized(message.into())
    }

    pub fn rate_limited(message: impl Into<String>) -> Self {
        Self::RateLimited(message.into())
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Conflict {
            message: message.into(),
            reason: None,
        }
    }

    pub fn conflict_reason(reason: ConflictReason, message: impl Into<String>) -> Self {
        Self::Conflict {
            message: message.into(),
            reason: Some(reason),
        }
    }

    pub fn unexpected(message: impl Into<String>) -> Self {
        Self::Unexpected(message.into())
    }
}

pub(crate) fn stale_version(entity: &str, expected: &str) -> AppError {
    AppError::conflict_reason(
        ConflictReason::StaleVersion,
        format!("{entity} changed since {expected}"),
    )
}

pub fn require_version(entity: &str, current: &str, expected: Option<&str>) -> Result<()> {
    if let Some(expected) = expected
        && expected != current
    {
        return Err(stale_version(entity, expected));
    }
    Ok(())
}

fn is_sqlite_lock_code(code: i32) -> bool {
    matches!(code & 0xff, SQLITE_BUSY | SQLITE_LOCKED)
}

fn is_sqlite_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(|database| database.is_unique_violation())
}

fn is_sqlite_project_prefix_conflict(error: &sqlx::Error) -> bool {
    error.as_database_error().is_some_and(|database| {
        database.code().and_then(|code| code.parse::<i32>().ok()) == Some(SQLITE_CONSTRAINT_TRIGGER)
            && database
                .message()
                .contains("project prefix conflicts with an existing prefix")
    })
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        let message = error.to_string();
        let conflict = error
            .as_database_error()
            .and_then(|database| database.code())
            .and_then(|code| code.parse::<i32>().ok())
            .is_some_and(is_sqlite_lock_code)
            || is_sqlite_unique_violation(&error)
            || is_sqlite_project_prefix_conflict(&error);

        if conflict {
            Self::conflict(message)
        } else {
            Self::Unexpected(message)
        }
    }
}

pub(crate) trait SqliteWriteResult<T> {
    fn conflict_with(self, message: impl Into<String>) -> Result<T>;
}

impl<T> SqliteWriteResult<T> for std::result::Result<T, sqlx::Error> {
    fn conflict_with(self, message: impl Into<String>) -> Result<T> {
        self.map_err(|error| {
            if is_sqlite_unique_violation(&error) || is_sqlite_project_prefix_conflict(&error) {
                AppError::conflict(message)
            } else {
                AppError::from(error)
            }
        })
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        Self::Unexpected(error.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(error: serde_json::Error) -> Self {
        Self::Unexpected(error.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AppErrorKind {
    Validation,
    NotFound,
    Forbidden,
    Unauthorized,
    RateLimited,
    Conflict,
    Unexpected,
}

impl AppErrorKind {
    pub const ALL: [Self; 7] = [
        Self::Validation,
        Self::NotFound,
        Self::Forbidden,
        Self::Unauthorized,
        Self::RateLimited,
        Self::Conflict,
        Self::Unexpected,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Validation => "validation",
            Self::NotFound => "not_found",
            Self::Forbidden => "forbidden",
            Self::Unauthorized => "unauthorized",
            Self::RateLimited => "rate_limited",
            Self::Conflict => "conflict",
            Self::Unexpected => "unexpected",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorStatus {
    BadRequest,
    NotFound,
    Forbidden,
    Unauthorized,
    TooManyRequests,
    Conflict,
    Internal,
}

impl ErrorStatus {
    pub fn as_u16(self) -> u16 {
        match self {
            Self::BadRequest => 400,
            Self::NotFound => 404,
            Self::Forbidden => 403,
            Self::Unauthorized => 401,
            Self::TooManyRequests => 429,
            Self::Conflict => 409,
            Self::Internal => 500,
        }
    }
}

pub type Result<T, E = AppError> = std::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_the_error_kinds() {
        assert_eq!(AppError::validation("x").status().as_u16(), 400);
        assert_eq!(AppError::not_found("x").status().as_u16(), 404);
        assert_eq!(AppError::unauthorized("x").status().as_u16(), 401);
        assert_eq!(AppError::rate_limited("x").status().as_u16(), 429);
        assert_eq!(
            AppError::rate_limited("x").kind(),
            AppErrorKind::RateLimited
        );
        assert_eq!(AppError::rate_limited("x").message(), "x");
        assert_eq!(AppError::conflict("x").status().as_u16(), 409);
        assert_eq!(AppError::unexpected("x").status().as_u16(), 500);
        assert_eq!(AppError::unexpected("x").kind(), AppErrorKind::Unexpected);
        assert_eq!(AppError::validation("x").message(), "x");
        let stale = AppError::conflict_reason(ConflictReason::StaleVersion, "x");
        assert_eq!(stale.status().as_u16(), 409);
        assert_eq!(stale.kind(), AppErrorKind::Conflict);
        assert_eq!(stale.reason(), Some(ConflictReason::StaleVersion));
        assert_eq!(stale.message(), "x");
        assert_eq!(AppError::conflict("x").reason(), None);
    }

    #[test]
    fn formats_missing_entities_and_hints() {
        let project = crate::ProjectId::new("ABCD1234");
        let error = AppError::missing(&project);
        assert_eq!(error.kind(), AppErrorKind::NotFound);
        assert_eq!(error.message(), "project ABCD1234 not found");
        let task = crate::TaskKey::new("LOG-1");
        let hint = AppError::missing_with_hint(&task, "moved to spa");
        assert_eq!(hint.message(), "task LOG-1 not found - moved to spa");
    }

    #[test]
    fn classifies_only_mismatched_versions_as_stale() {
        assert!(require_version("plan PL-1", "v2", None).is_ok());
        assert!(require_version("plan PL-1", "v2", Some("v2")).is_ok());
        let stale = require_version("plan PL-1", "v2", Some("v1")).expect_err("stale version");
        assert_eq!(stale.reason(), Some(ConflictReason::StaleVersion));
        assert_eq!(stale.message(), "plan PL-1 changed since v1");
    }

    #[test]
    fn wraps_a_sqlx_error_as_unexpected() {
        let error = AppError::from(sqlx::Error::RowNotFound);
        assert_eq!(error.kind(), AppErrorKind::Unexpected);
    }

    #[tokio::test]
    async fn classifies_sqlite_unique_violations_as_conflicts() {
        let db = crate::Db::open(":memory:").await.expect("open");
        db.migrate().await.expect("migrate");

        sqlx::query("INSERT INTO tags (name, archived, created_at) VALUES ('rust', 0, '2026-01-01T00:00:00.000Z')")
            .execute(db.pool())
            .await
            .expect("first insert");

        let duplicate = sqlx::query("INSERT INTO tags (name, archived, created_at) VALUES ('rust', 0, '2026-01-01T00:00:00.000Z')")
            .execute(db.pool())
            .await
            .expect_err("duplicate insert");
        assert_eq!(AppError::from(duplicate).kind(), AppErrorKind::Conflict);

        let tagged = sqlx::query("INSERT INTO tags (name, archived, created_at) VALUES ('rust', 0, '2026-01-01T00:00:00.000Z')")
            .execute(db.pool())
            .await
            .conflict_with("tag rust already exists")
            .expect_err("duplicate via conflict_with");
        assert_eq!(tagged.kind(), AppErrorKind::Conflict);
        assert_eq!(tagged.message(), "tag rust already exists");
    }

    #[tokio::test]
    async fn keeps_other_sqlite_errors_unexpected() {
        let db = crate::Db::open(":memory:").await.expect("open");
        db.migrate().await.expect("migrate");
        sqlx::query("CREATE TRIGGER reject_tag BEFORE INSERT ON tags WHEN NEW.name = 'reject' BEGIN SELECT RAISE(ABORT, 'reject'); END")
            .execute(db.pool())
            .await
            .expect("trigger");

        let error = sqlx::query("INSERT INTO tags (name, archived, created_at) VALUES ('reject', 0, '2026-01-01T00:00:00.000Z')")
            .execute(db.pool())
            .await
            .expect_err("trigger rejection");
        assert!(!is_sqlite_unique_violation(&error));
        assert_eq!(AppError::from(error).kind(), AppErrorKind::Unexpected);
    }

    #[test]
    fn classifies_sqlite_lock_codes_by_their_primary_code() {
        use libsqlite3_sys::{
            SQLITE_BUSY_RECOVERY, SQLITE_BUSY_SNAPSHOT, SQLITE_BUSY_TIMEOUT, SQLITE_CONSTRAINT,
            SQLITE_ERROR, SQLITE_LOCKED_SHAREDCACHE, SQLITE_LOCKED_VTAB, SQLITE_NOMEM,
        };

        for code in [
            SQLITE_BUSY,
            SQLITE_LOCKED,
            SQLITE_BUSY_RECOVERY,
            SQLITE_BUSY_SNAPSHOT,
            SQLITE_BUSY_TIMEOUT,
            SQLITE_LOCKED_SHAREDCACHE,
            SQLITE_LOCKED_VTAB,
        ] {
            assert!(is_sqlite_lock_code(code), "code {code}");
        }

        for code in [SQLITE_ERROR, SQLITE_CONSTRAINT, SQLITE_NOMEM] {
            assert!(!is_sqlite_lock_code(code), "code {code}");
        }
    }
}
