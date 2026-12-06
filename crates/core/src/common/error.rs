use libsqlite3_sys::{SQLITE_BUSY, SQLITE_CONSTRAINT_TRIGGER, SQLITE_LOCKED};
use schemars::JsonSchema;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Stale(String),
    #[error("{0}")]
    Unexpected(String),
}

impl AppError {
    pub fn kind(&self) -> AppErrorKind {
        match self {
            Self::Validation(_) => AppErrorKind::Validation,
            Self::NotFound(_) => AppErrorKind::NotFound,
            Self::Conflict(_) | Self::Stale(_) => AppErrorKind::Conflict,
            Self::Unexpected(_) => AppErrorKind::Unexpected,
        }
    }

    pub fn status(&self) -> ErrorStatus {
        match self.kind() {
            AppErrorKind::Validation => ErrorStatus::BadRequest,
            AppErrorKind::NotFound => ErrorStatus::NotFound,
            AppErrorKind::Conflict => ErrorStatus::Conflict,
            AppErrorKind::Unexpected => ErrorStatus::Internal,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Validation(message)
            | Self::NotFound(message)
            | Self::Conflict(message)
            | Self::Stale(message)
            | Self::Unexpected(message) => message,
        }
    }

    pub fn reason(&self) -> Option<&'static str> {
        match self {
            Self::Stale(_) => Some("stale_version"),
            _ => None,
        }
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Conflict(message.into())
    }

    pub fn stale(message: impl Into<String>) -> Self {
        Self::Stale(message.into())
    }

    pub fn unexpected(message: impl Into<String>) -> Self {
        Self::Unexpected(message.into())
    }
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
            Self::Conflict(message)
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
                AppError::Conflict(message.into())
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
    Conflict,
    Unexpected,
}

impl AppErrorKind {
    pub const ALL: [Self; 4] = [
        Self::Validation,
        Self::NotFound,
        Self::Conflict,
        Self::Unexpected,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorStatus {
    BadRequest,
    NotFound,
    Conflict,
    Internal,
}

impl ErrorStatus {
    pub fn as_u16(self) -> u16 {
        match self {
            Self::BadRequest => 400,
            Self::NotFound => 404,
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
        assert_eq!(AppError::conflict("x").status().as_u16(), 409);
        assert_eq!(AppError::unexpected("x").status().as_u16(), 500);
        assert_eq!(AppError::unexpected("x").kind(), AppErrorKind::Unexpected);
        assert_eq!(AppError::validation("x").message(), "x");
        assert_eq!(AppError::stale("x").status().as_u16(), 409);
        assert_eq!(AppError::stale("x").kind(), AppErrorKind::Conflict);
        assert_eq!(AppError::stale("x").reason(), Some("stale_version"));
        assert_eq!(AppError::conflict("x").reason(), None);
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
