use super::{AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum OpsError {
    #[error("items must contain between 1 and 100 entries")]
    BatchItemsOutOfRange,
    #[error("$ref step is not a number: {path}")]
    RefStepNotNumber { path: String },
    #[error("$ref step {index} is not earlier than step {current}")]
    RefStepNotEarlier { index: usize, current: usize },
    #[error("$ref has an empty path: {path}")]
    RefEmptyPath { path: String },
    #[error("invalid $ref: {detail}")]
    RefInvalid { detail: String },
    #[error("$ref {path} has no field {segment}")]
    RefNoField { path: String, segment: String },
    #[error("$ref {path}: {segment} is not an array index")]
    RefNotArrayIndex { path: String, segment: String },
    #[error("$ref {path}: index {index} is out of range")]
    RefIndexOutOfRange { path: String, index: usize },
    #[error("$ref {path} cannot descend into a scalar")]
    RefScalar { path: String },
    #[error("calls must contain between 1 and {max} steps")]
    BatchCallsOutOfRange { max: usize },
    #[error("{tool} cannot run in a batch")]
    ToolNotAllowed { tool: String },
    #[error("no operation named {tool}")]
    UnknownOperation { tool: String },
    #[error("project_id must not be empty")]
    ProjectIdEmpty,
    #[error(
        "project {id} has no repository: set the repository with projects_update before creating a webhook token"
    )]
    ProjectRepositoryMissing { id: String },
    #[error("invalid backup name: {name}")]
    InvalidBackupName { name: String },
    #[error("unknown operation {name}")]
    UnknownActivityOperation { name: String },
    #[error("{id} is not a task id")]
    NotTaskId { id: String },
    #[error("task {id} does not belong to project {prefix}")]
    TaskProjectMismatch { id: String, prefix: String },
    #[error("field must be 'description' or 'comment'")]
    SearchFieldInvalid,
    #[error("give either path or content_base64")]
    AttachmentSourceAmbiguous,
    #[error("the operation has no transaction")]
    OperationWithoutTransaction,
    #[error("the request body is not json: {source}")]
    RequestBodyNotJson { source: serde_json::Error },
    #[error("attachment_id: expected a string with the attachment id")]
    AttachmentIdNotString,
    #[error("Input validation error for {tool}: {source}")]
    InputParseFailed {
        tool: String,
        source: serde_json::Error,
    },
    #[error("xboct_log_call cannot call {tool}")]
    CallToolNotAllowed { tool: String },
    #[error("{problem}")]
    InputInvalid { problem: InputProblem },
}

#[derive(Debug)]
pub struct InputProblem {
    message: String,
    hint: Option<&'static str>,
    suggestion: Option<String>,
    allowed: Vec<String>,
}

impl InputProblem {
    pub fn new(message: String) -> Self {
        Self {
            message,
            hint: None,
            suggestion: None,
            allowed: Vec::new(),
        }
    }

    pub fn with_hint(mut self, hint: Option<&'static str>) -> Self {
        self.hint = hint;
        self
    }

    pub fn with_suggestion(mut self, suggestion: Option<String>) -> Self {
        self.suggestion = suggestion;
        self
    }

    pub fn with_allowed(mut self, allowed: Vec<String>) -> Self {
        self.allowed = allowed;
        self
    }

    pub fn message(&self) -> String {
        self.to_string()
    }
}

impl std::fmt::Display for InputProblem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)?;
        if let Some(hint) = self.hint {
            write!(formatter, ": {hint}")?;
        }
        if let Some(guess) = &self.suggestion {
            write!(formatter, " Did you mean `{guess}`?")?;
        }
        if !self.allowed.is_empty() {
            write!(formatter, "; allowed fields: {}", self.allowed.join(", "))?;
        }
        Ok(())
    }
}

impl AppErrorDomain for OpsError {
    fn kind(&self) -> AppErrorKind {
        match self {
            Self::BatchItemsOutOfRange
            | Self::RefStepNotNumber { .. }
            | Self::RefStepNotEarlier { .. }
            | Self::RefEmptyPath { .. }
            | Self::RefInvalid { .. }
            | Self::RefNoField { .. }
            | Self::RefNotArrayIndex { .. }
            | Self::RefIndexOutOfRange { .. }
            | Self::RefScalar { .. }
            | Self::BatchCallsOutOfRange { .. }
            | Self::ToolNotAllowed { .. }
            | Self::UnknownOperation { .. }
            | Self::ProjectIdEmpty
            | Self::ProjectRepositoryMissing { .. }
            | Self::InvalidBackupName { .. }
            | Self::UnknownActivityOperation { .. }
            | Self::NotTaskId { .. }
            | Self::TaskProjectMismatch { .. }
            | Self::SearchFieldInvalid
            | Self::AttachmentSourceAmbiguous
            | Self::RequestBodyNotJson { .. }
            | Self::AttachmentIdNotString
            | Self::InputParseFailed { .. }
            | Self::CallToolNotAllowed { .. }
            | Self::InputInvalid { .. } => AppErrorKind::Validation,
            Self::OperationWithoutTransaction => AppErrorKind::Unexpected,
        }
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
