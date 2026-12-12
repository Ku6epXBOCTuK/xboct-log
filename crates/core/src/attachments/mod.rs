use schemars::JsonSchema;

use std::path::Path;

use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::common::now_iso;
use crate::fetch::fetch_by_id;
use crate::ids::{AttachmentId, TaskKey};
use crate::media::{attachment_format, extension_of, stored_path};
use crate::{AppError, Result, Sql};

pub const MAX_ATTACHMENT_SIZE: u64 = 20 * 1024 * 1024;
pub const ATTACHMENT_PURGE_KEEP_DAYS: i64 = 30;

macro_rules! columns {
    () => {
        "a.id, (SELECT key FROM task_keys WHERE task_id = t.id) AS task_id, a.file_name, a.mime_type, a.size, a.stored_name, a.created_at, a.deleted_at"
    };
}

const SELECT_BY_ID: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM task_attachments a JOIN tasks t ON t.id = a.task_id WHERE a.id = ?"
);
const SELECT_OF: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM task_attachments a JOIN tasks t ON t.id = a.task_id
     JOIN task_keys tk ON tk.task_id = t.id
     WHERE a.deleted_at IS NULL ORDER BY tk.key ASC, a.created_at ASC"
);
const SELECT_OF_TASK: &str = concat!(
    "SELECT ",
    columns!(),
    " FROM task_attachments a JOIN tasks t ON t.id = a.task_id
     WHERE t.id = (SELECT task_id FROM task_keys WHERE key = ?) AND a.deleted_at IS NULL
     ORDER BY a.created_at ASC, a.id ASC"
);
const SELECT_DELETED: &str = concat!(
    "SELECT ",
    columns!(),
    ", t.title AS task_title FROM task_attachments a
     JOIN tasks t ON t.id = a.task_id WHERE a.deleted_at IS NOT NULL
     ORDER BY a.deleted_at DESC, a.id ASC"
);
const SELECT_DELETED_OF_TASK: &str = concat!(
    "SELECT ",
    columns!(),
    ", t.title AS task_title FROM task_attachments a
     JOIN tasks t ON t.id = a.task_id
     WHERE t.id = (SELECT task_id FROM task_keys WHERE key = ?) AND a.deleted_at IS NOT NULL
     ORDER BY a.deleted_at DESC, a.id ASC"
);

#[derive(Debug, Clone, FromRow)]
struct Row {
    id: String,
    task_id: String,
    file_name: String,
    mime_type: Option<String>,
    size: i64,
    stored_name: String,
    created_at: String,
    deleted_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
pub struct Attachment {
    pub id: AttachmentId,
    pub task_id: TaskKey,
    pub file_name: String,
    pub mime_type: Option<String>,
    pub size: i64,
    pub created_at: String,
    pub uri: String,
    pub missing: bool,
    pub deleted_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DeletedAttachment {
    #[serde(flatten)]
    pub attachment: Attachment,
    pub task_title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct MovedAttachment {
    pub item: Attachment,
    pub previous_task_id: TaskKey,
    pub was_deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PurgedAttachment {
    pub id: AttachmentId,
    pub task_id: TaskKey,
    pub file_name: String,
    pub file_removed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AttachmentCheck {
    pub ok: Vec<Attachment>,
    pub missing: Vec<Attachment>,
}

pub fn attachment_uri(id: &AttachmentId) -> String {
    format!("xboct-log://attachment/{id}")
}

fn to_attachment(row: &Row, missing: bool) -> Result<Attachment> {
    Ok(Attachment {
        id: AttachmentId::parse(&row.id)?,
        task_id: TaskKey::new(row.task_id.clone()),
        file_name: row.file_name.clone(),
        mime_type: row.mime_type.clone(),
        size: row.size,
        created_at: row.created_at.clone(),
        uri: attachment_uri(&AttachmentId::parse(&row.id)?),
        missing,
        deleted_at: row.deleted_at.clone(),
    })
}

async fn is_missing(media_dir: &Path, row: &Row) -> bool {
    tokio::fs::metadata(stored_path(media_dir, &row.id, &row.stored_name))
        .await
        .is_err()
}

async fn row_by_id(mut sql: impl Sql, id: &AttachmentId) -> Result<Option<Row>> {
    let mut conn = sql.conn().await?;
    fetch_by_id(sqlx::query(SELECT_BY_ID).bind(id.as_str()), &mut *conn).await
}

async fn rows_of(mut sql: impl Sql, task_id: Option<&TaskKey>) -> Result<Vec<Row>> {
    let mut conn = sql.conn().await?;
    let rows = match task_id {
        None => {
            sqlx::query_as::<_, Row>(SELECT_OF)
                .fetch_all(&mut *conn)
                .await?
        }
        Some(task_id) => {
            sqlx::query_as::<_, Row>(SELECT_OF_TASK)
                .bind(task_id.as_str())
                .fetch_all(&mut *conn)
                .await?
        }
    };
    Ok(rows)
}

#[derive(Debug, Clone, FromRow)]
struct DeletedRow {
    #[sqlx(flatten)]
    row: Row,
    task_title: Option<String>,
}

async fn deleted_rows_of(
    mut sql: impl Sql,
    task_id: Option<&TaskKey>,
) -> Result<Vec<(Row, Option<String>)>> {
    let mut conn = sql.conn().await?;
    let rows: Vec<DeletedRow> = match task_id {
        None => sqlx::query_as(SELECT_DELETED).fetch_all(&mut *conn).await?,
        Some(task_id) => {
            sqlx::query_as(SELECT_DELETED_OF_TASK)
                .bind(task_id.as_str())
                .fetch_all(&mut *conn)
                .await?
        }
    };
    Ok(rows
        .into_iter()
        .map(|row| (row.row, row.task_title))
        .collect())
}

async fn with_missing(media_dir: &Path, rows: Vec<Row>) -> Result<Vec<Attachment>> {
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let missing = is_missing(media_dir, &row).await;
        items.push(to_attachment(&row, missing)?);
    }
    Ok(items)
}

mod lifecycle;
mod read;
mod write;
pub use lifecycle::{
    copy_attachment, delete_attachment, move_attachment, purge_attachment, restore_attachment,
};
pub use read::{
    attachment_by_id, list_all_attachments, list_attachments, list_deleted_attachments,
    verify_attachments,
};
pub(crate) use write::add_attachment_tx;
pub(crate) use write::decode_base64;
#[cfg(test)]
pub(crate) use write::safe_name;
pub(crate) use write::write_stored_file;
pub use write::{add_attachment, add_attachment_from_base64, add_attachment_from_path};

#[cfg(test)]
mod tests;
