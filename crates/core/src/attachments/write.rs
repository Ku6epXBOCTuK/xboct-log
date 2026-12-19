use crate::AttachmentsError;
use std::path::Path;

use super::*;
use crate::{Tx, WriteTarget};

pub(crate) fn safe_name(name: &str) -> String {
    let base = name.rsplit(['\\', '/']).next().unwrap_or("file").trim();
    let cleaned: String = base
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '-' | ' ') {
                character
            } else {
                '_'
            }
        })
        .take(120)
        .collect();
    if cleaned.is_empty() {
        "file".to_owned()
    } else {
        cleaned
    }
}

pub(crate) async fn add_attachment_tx(
    tx: &mut Tx,
    media: &MediaStore,
    task_id: &str,
    name: &AttachmentName,
    data: &AttachmentData,
) -> Result<Attachment> {
    let format = name.format();
    let extension = extension_of(name.as_str()).unwrap_or_default();
    let name = safe_name(name.as_str());
    let bytes = data.as_bytes();
    let id = AttachmentId::generate();
    let stored_name = format!("{id}.{extension}");
    media.create(tx, id.as_str(), &stored_name, bytes).await?;

    let created_at = now_iso();
    sqlx::query(
        "INSERT INTO task_attachments (id, task_id, file_name, mime_type, size, stored_name, created_at)
         VALUES (?, (SELECT task_id FROM task_keys WHERE key = ?), ?, ?, ?, ?, ?)",
    )
    .bind(id.as_str())
    .bind(task_id)
    .bind(&name)
    .bind(format.mime)
    .bind(bytes.len() as i64)
    .bind(&stored_name)
    .bind(&created_at)
    .execute(&mut **tx)
    .await?;

    Ok(Attachment {
        id: id.clone(),
        task_id: TaskKey::new(task_id),
        file_name: name,
        mime_type: Some(format.mime.to_owned()),
        size: bytes.len() as i64,
        created_at,
        uri: attachment_uri(&id),
        missing: false,
        deleted_at: None,
    })
}

async fn add_attachment_upload(
    target: impl Into<WriteTarget<'_>>,
    media_dir: impl AsRef<Path>,
    task_id: &str,
    name: &AttachmentName,
    data: &AttachmentData,
) -> Result<Attachment> {
    let media = MediaStore::new(media_dir.as_ref());
    match target.into() {
        WriteTarget::Db(db) => {
            let mut tx = db.begin().await?;
            let value = add_attachment_tx(&mut tx, &media, task_id, name, data).await?;
            tx.commit().await?;
            Ok(value)
        }
        WriteTarget::ArcDb(db) => {
            let mut tx = db.begin().await?;
            let value = add_attachment_tx(&mut tx, &media, task_id, name, data).await?;
            tx.commit().await?;
            Ok(value)
        }
        WriteTarget::Tx(tx) => add_attachment_tx(tx, &media, task_id, name, data).await,
    }
}

pub async fn add_attachment(
    target: impl Into<WriteTarget<'_>>,
    media_dir: impl AsRef<Path>,
    task_id: &str,
    file_name: &str,
    data: &[u8],
) -> Result<Attachment> {
    let name = AttachmentName::parse(file_name)?;
    let data = AttachmentData::new(data.to_vec())?;
    add_attachment_upload(target, media_dir, task_id, &name, &data).await
}

pub async fn add_attachment_from_path(
    target: impl Into<WriteTarget<'_>>,
    media_dir: impl AsRef<Path>,
    task_id: &str,
    source_path: &str,
) -> Result<Attachment> {
    let data =
        tokio::fs::read(source_path)
            .await
            .map_err(|_| AttachmentsError::SourceFileUnreadable {
                source_path: source_path.to_string(),
            })?;
    let name = AttachmentName::parse(source_path)?;
    let data = AttachmentData::new(data)?;
    add_attachment_upload(target, media_dir, task_id, &name, &data).await
}

pub async fn add_attachment_from_base64(
    target: impl Into<WriteTarget<'_>>,
    media_dir: impl AsRef<Path>,
    task_id: &str,
    file_name: &str,
    content: &str,
) -> Result<Attachment> {
    let data = AttachmentData::from_base64(content)?;
    let name = AttachmentName::parse(file_name)?;
    add_attachment_upload(target, media_dir, task_id, &name, &data).await
}
