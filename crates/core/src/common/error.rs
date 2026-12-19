use std::fmt;

use libsqlite3_sys::{SQLITE_BUSY, SQLITE_CONSTRAINT_TRIGGER, SQLITE_LOCKED};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

mod access;
mod activity;
mod attachments;
mod auth;
mod backups;
mod common;
mod documents;
mod ops;
mod plans;
mod tasks;
mod unexpected;
mod workspace;

pub use access::*;
pub use activity::*;
pub use attachments::*;
pub use auth::*;
pub use backups::*;
pub use common::*;
pub use documents::*;
pub use ops::*;
pub use plans::*;
pub use tasks::*;
pub use unexpected::*;
pub use workspace::*;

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

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{} {id} not found{}", .entity, .hint.as_ref().map(|hint| format!(" - {hint}")).unwrap_or_default())]
pub struct Missing {
    entity: &'static str,
    id: String,
    hint: Option<String>,
}

impl Missing {
    pub fn new<T: MissingEntity>(id: &T) -> Self {
        Self {
            entity: T::ENTITY,
            id: id.to_string(),
            hint: None,
        }
    }

    pub fn with_hint<T: MissingEntity>(id: &T, hint: impl Into<String>) -> Self {
        Self {
            entity: T::ENTITY,
            id: id.to_string(),
            hint: Some(hint.into()),
        }
    }
}

pub(crate) trait AppErrorDomain: fmt::Display + fmt::Debug {
    fn kind(&self) -> AppErrorKind;
    fn reason(&self) -> Option<ConflictReason> {
        None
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextKey {
    Index,
    Tool,
    Kind,
}

impl ContextKey {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Index => "index",
            Self::Tool => "tool",
            Self::Kind => "kind",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepContext {
    pub index: usize,
    pub tool: String,
}

impl StepContext {
    pub fn entries(&self, kind: AppErrorKind) -> Vec<(ContextKey, String)> {
        vec![
            (ContextKey::Index, self.index.to_string()),
            (ContextKey::Tool, self.tool.clone()),
            (ContextKey::Kind, kind.as_str().to_string()),
        ]
    }
}

#[derive(Debug)]
pub enum AppError {
    Missing(Missing),
    Workspace(WorkspaceError),
    Tasks(TasksError),
    Plans(PlansError),
    Documents(DocumentsError),
    Attachments(AttachmentsError),
    Backups(BackupsError),
    Activity(ActivityError),
    Common(CommonError),
    Access(AccessError),
    Auth(AuthError),
    Ops(OpsError),
    Unexpected(UnexpectedError),
    Context {
        error: Box<AppError>,
        context: StepContext,
    },
}

impl AppError {
    pub fn kind(&self) -> AppErrorKind {
        match self {
            Self::Missing(_) => AppErrorKind::NotFound,
            Self::Workspace(error) => error.kind(),
            Self::Tasks(error) => error.kind(),
            Self::Plans(error) => error.kind(),
            Self::Documents(error) => error.kind(),
            Self::Attachments(error) => error.kind(),
            Self::Backups(error) => error.kind(),
            Self::Activity(error) => error.kind(),
            Self::Common(error) => error.kind(),
            Self::Access(error) => error.kind(),
            Self::Auth(error) => error.kind(),
            Self::Ops(error) => error.kind(),
            Self::Unexpected(error) => error.kind(),
            Self::Context { error, .. } => error.kind(),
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

    pub fn message(&self) -> String {
        self.to_string()
    }

    pub fn reason(&self) -> Option<ConflictReason> {
        match self {
            Self::Workspace(error) => error.reason(),
            Self::Tasks(error) => error.reason(),
            Self::Plans(error) => error.reason(),
            Self::Documents(error) => error.reason(),
            Self::Attachments(error) => error.reason(),
            Self::Backups(error) => error.reason(),
            Self::Activity(error) => error.reason(),
            Self::Common(error) => error.reason(),
            Self::Access(error) => error.reason(),
            Self::Auth(error) => error.reason(),
            Self::Ops(error) => error.reason(),
            Self::Unexpected(error) => error.reason(),
            Self::Missing(_) | Self::Context { .. } => None,
        }
    }

    pub fn missing<T: MissingEntity>(id: &T) -> Self {
        Self::Missing(Missing::new(id))
    }

    pub fn missing_with_hint<T: MissingEntity>(id: &T, hint: impl Into<String>) -> Self {
        Self::Missing(Missing::with_hint(id, hint))
    }

    pub fn batch_step(index: usize, tool: &str, error: AppError) -> Self {
        Self::Context {
            error: Box::new(error),
            context: StepContext {
                index,
                tool: tool.to_string(),
            },
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(error) => error.fmt(formatter),
            Self::Workspace(error) => error.fmt(formatter),
            Self::Tasks(error) => error.fmt(formatter),
            Self::Plans(error) => error.fmt(formatter),
            Self::Documents(error) => error.fmt(formatter),
            Self::Attachments(error) => error.fmt(formatter),
            Self::Backups(error) => error.fmt(formatter),
            Self::Activity(error) => error.fmt(formatter),
            Self::Common(error) => error.fmt(formatter),
            Self::Access(error) => error.fmt(formatter),
            Self::Auth(error) => error.fmt(formatter),
            Self::Ops(error) => error.fmt(formatter),
            Self::Unexpected(error) => error.fmt(formatter),
            Self::Context { error, context } => {
                write!(
                    formatter,
                    "batch step {} ({}): {error}",
                    context.index, context.tool
                )
            }
        }
    }
}

impl std::error::Error for AppError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Missing(error) => Some(error),
            Self::Workspace(error) => Some(error),
            Self::Tasks(error) => Some(error),
            Self::Plans(error) => Some(error),
            Self::Documents(error) => Some(error),
            Self::Attachments(error) => Some(error),
            Self::Backups(error) => Some(error),
            Self::Activity(error) => Some(error),
            Self::Common(error) => Some(error),
            Self::Access(error) => Some(error),
            Self::Auth(error) => Some(error),
            Self::Ops(error) => Some(error),
            Self::Unexpected(error) => Some(error),
            Self::Context { error, .. } => Some(error.as_ref()),
        }
    }
}

impl From<WorkspaceError> for AppError {
    fn from(error: WorkspaceError) -> Self {
        Self::Workspace(error)
    }
}

impl From<TasksError> for AppError {
    fn from(error: TasksError) -> Self {
        Self::Tasks(error)
    }
}

impl From<PlansError> for AppError {
    fn from(error: PlansError) -> Self {
        Self::Plans(error)
    }
}

impl From<DocumentsError> for AppError {
    fn from(error: DocumentsError) -> Self {
        Self::Documents(error)
    }
}

impl From<AttachmentsError> for AppError {
    fn from(error: AttachmentsError) -> Self {
        Self::Attachments(error)
    }
}

impl From<BackupsError> for AppError {
    fn from(error: BackupsError) -> Self {
        Self::Backups(error)
    }
}

impl From<ActivityError> for AppError {
    fn from(error: ActivityError) -> Self {
        Self::Activity(error)
    }
}

impl From<CommonError> for AppError {
    fn from(error: CommonError) -> Self {
        Self::Common(error)
    }
}

impl From<AccessError> for AppError {
    fn from(error: AccessError) -> Self {
        Self::Access(error)
    }
}

impl From<AuthError> for AppError {
    fn from(error: AuthError) -> Self {
        Self::Auth(error)
    }
}

impl From<OpsError> for AppError {
    fn from(error: OpsError) -> Self {
        Self::Ops(error)
    }
}

impl From<UnexpectedError> for AppError {
    fn from(error: UnexpectedError) -> Self {
        Self::Unexpected(error)
    }
}

#[derive(Debug)]
pub struct VersionedEntity {
    kind: &'static str,
    id: String,
}

impl VersionedEntity {
    pub fn plan(id: impl Into<String>) -> Self {
        Self {
            kind: "plan",
            id: id.into(),
        }
    }

    pub fn plan_note(id: impl Into<String>) -> Self {
        Self {
            kind: "plan note",
            id: id.into(),
        }
    }

    pub fn document(id: impl Into<String>) -> Self {
        Self {
            kind: "document",
            id: id.into(),
        }
    }
}

impl fmt::Display for VersionedEntity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.kind, self.id)
    }
}

pub(crate) fn stale_version(entity: VersionedEntity, expected: &str) -> AppError {
    CommonError::StaleVersion {
        entity,
        expected: expected.to_string(),
    }
    .into()
}

pub fn require_version(
    entity: VersionedEntity,
    current: &str,
    expected: Option<&str>,
) -> Result<()> {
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
        let conflict = error
            .as_database_error()
            .and_then(|database| database.code())
            .and_then(|code| code.parse::<i32>().ok())
            .is_some_and(is_sqlite_lock_code)
            || is_sqlite_unique_violation(&error)
            || is_sqlite_project_prefix_conflict(&error);

        if conflict {
            CommonError::DatabaseConflict { source: error }.into()
        } else {
            UnexpectedError::Database { source: error }.into()
        }
    }
}

pub trait SqliteWriteResult<T> {
    fn conflict_with<E>(self, error: E) -> Result<T>
    where
        E: Into<AppError>;
}

impl<T> SqliteWriteResult<T> for std::result::Result<T, sqlx::Error> {
    fn conflict_with<E>(self, error: E) -> Result<T>
    where
        E: Into<AppError>,
    {
        self.map_err(|source| {
            if is_sqlite_unique_violation(&source) || is_sqlite_project_prefix_conflict(&source) {
                error.into()
            } else {
                AppError::from(source)
            }
        })
    }
}

impl From<std::io::Error> for AppError {
    fn from(source: std::io::Error) -> Self {
        UnexpectedError::Io { source }.into()
    }
}

impl From<serde_json::Error> for AppError {
    fn from(source: serde_json::Error) -> Self {
        UnexpectedError::Json { source }.into()
    }
}
