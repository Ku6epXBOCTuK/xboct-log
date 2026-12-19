use super::{AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum AttachmentsError {
    #[error("the file type of {value} is not supported")]
    UnsupportedType { value: String },
    #[error("the file is empty")]
    FileEmpty,
    #[error("the file is too large: {megabytes} MB, the limit is 20 MB")]
    FileTooLarge { megabytes: i64 },
    #[error("the content is not valid base64")]
    InvalidBase64,
    #[error("the file {source_path} cannot be read")]
    SourceFileUnreadable { source_path: String },
    #[error("the task {task_id} of the attachment {id} is gone")]
    TaskGone { task_id: String, id: String },
    #[error("the task {task_id} is deleted: restore the task first")]
    TaskDeleted { task_id: String },
    #[error("the file {file_name} of the attachment {id} is gone from the media folder")]
    FileGone { file_name: String, id: String },
    #[error(
        "the file {file_name} of the attachment {id} is gone from the media folder, there is nothing to restore"
    )]
    RestoreFileGone { file_name: String, id: String },
    #[error(
        "the file {file_name} of the attachment {id} is gone from the media folder, there is nothing to copy"
    )]
    CopyFileGone { file_name: String, id: String },
    #[error("the attachment {id} is already on the task {target}")]
    AlreadyOnTask { id: String, target: String },
}

impl AppErrorDomain for AttachmentsError {
    fn kind(&self) -> AppErrorKind {
        match self {
            Self::UnsupportedType { .. }
            | Self::FileEmpty
            | Self::FileTooLarge { .. }
            | Self::InvalidBase64
            | Self::TaskDeleted { .. }
            | Self::AlreadyOnTask { .. } => AppErrorKind::Validation,
            Self::SourceFileUnreadable { .. }
            | Self::TaskGone { .. }
            | Self::FileGone { .. }
            | Self::RestoreFileGone { .. }
            | Self::CopyFileGone { .. } => AppErrorKind::NotFound,
        }
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
