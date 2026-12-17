use super::*;
use crate::{Tx, WriteTarget};

pub async fn delete_attachment(mut sql: impl Sql, id: &AttachmentId) -> Result<Attachment> {
    let mut conn = sql.conn().await?;
    let row = row_by_id(&mut *conn, id)
        .await?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| AppError::missing(id))?;
    let now = now_iso();
    sqlx::query("UPDATE task_attachments SET deleted_at = ? WHERE id = ?")
        .bind(&now)
        .bind(id.as_str())
        .execute(&mut *conn)
        .await?;
    to_attachment(
        &Row {
            deleted_at: Some(now),
            ..row
        },
        false,
    )
}

pub async fn restore_attachment(
    mut sql: impl Sql,
    media_dir: &Path,
    id: &AttachmentId,
) -> Result<Attachment> {
    let mut conn = sql.conn().await?;
    let row = row_by_id(&mut *conn, id)
        .await?
        .filter(|row| row.deleted_at.is_some())
        .ok_or_else(|| AppError::missing(&DeletedAttachmentId::new(id.clone())))?;
    let deleted_at: Option<String> = sqlx::query_scalar(
        "SELECT deleted_at FROM tasks
             WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(&row.task_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| {
        AppError::not_found(format!(
            "the task {} of the attachment {id} is gone",
            row.task_id
        ))
    })?;
    if deleted_at.is_some() {
        return Err(AppError::validation(format!(
            "the task {} is deleted: restore the task first",
            row.task_id
        )));
    }
    if !MediaStore::new(media_dir)
        .exists(&row.id, &row.stored_name)
        .await
    {
        return Err(AppError::not_found(format!(
            "the file {} of the attachment {id} is gone from the media folder, there is nothing to restore",
            row.file_name
        )));
    }
    sqlx::query("UPDATE task_attachments SET deleted_at = NULL WHERE id = ?")
        .bind(id.as_str())
        .execute(&mut *conn)
        .await?;
    to_attachment(
        &Row {
            deleted_at: None,
            ..row
        },
        false,
    )
}

async fn task_deleted_at(mut sql: impl Sql, task_id: &TaskKey) -> Result<Option<Option<String>>> {
    let mut conn = sql.conn().await?;
    Ok(sqlx::query_scalar(
        "SELECT deleted_at FROM tasks
             WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(task_id.as_str())
    .fetch_optional(&mut *conn)
    .await?)
}

async fn check_target(
    mut sql: impl Sql,
    id: &AttachmentId,
    row: &Row,
    target: &TaskKey,
) -> Result<()> {
    let mut conn = sql.conn().await?;
    if row.task_id == target.as_str() {
        return Err(AppError::validation(format!(
            "the attachment {id} is already on the task {target}"
        )));
    }
    let deleted_at = task_deleted_at(&mut *conn, target)
        .await?
        .ok_or_else(|| AppError::missing(target))?;
    if deleted_at.is_some() {
        return Err(AppError::validation(format!(
            "the task {target} is deleted: restore the task first"
        )));
    }
    Ok(())
}

pub async fn move_attachment(
    mut sql: impl Sql,
    media_dir: &Path,
    id: &AttachmentId,
    target_task_id: &TaskKey,
) -> Result<MovedAttachment> {
    let mut conn = sql.conn().await?;
    let row = row_by_id(&mut *conn, id)
        .await?
        .ok_or_else(|| AppError::missing(id))?;
    check_target(&mut *conn, id, &row, target_task_id).await?;
    sqlx::query(
        "UPDATE task_attachments SET task_id = (SELECT task_id FROM task_keys WHERE key = ?), deleted_at = NULL
         WHERE id = ?",
    )
    .bind(target_task_id.as_str())
    .bind(id.as_str())
    .execute(&mut *conn)
    .await?;
    let missing = is_missing(&MediaStore::new(media_dir), &row).await;
    let was_deleted = row.deleted_at.is_some();
    Ok(MovedAttachment {
        item: to_attachment(
            &Row {
                task_id: target_task_id.as_str().to_owned(),
                deleted_at: None,
                ..row.clone()
            },
            missing,
        )?,
        previous_task_id: TaskKey::new(row.task_id),
        was_deleted,
    })
}

async fn copy_attachment_tx(
    tx: &mut Tx,
    media: &MediaStore,
    id: &AttachmentId,
    target_task_id: &TaskKey,
) -> Result<Attachment> {
    let row = row_by_id(&mut *tx, id)
        .await?
        .ok_or_else(|| AppError::missing(id))?;
    check_target(&mut *tx, id, &row, target_task_id).await?;
    let Some(data) = media.read(&row.id, &row.stored_name).await? else {
        return Err(AppError::not_found(format!(
            "the file {} of the attachment {id} is gone from the media folder, there is nothing to copy",
            row.file_name
        )));
    };
    let new_id = AttachmentId::generate();
    let extension = row
        .stored_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_owned())
        .unwrap_or_default();
    let stored_name = if extension.is_empty() {
        new_id.as_str().to_owned()
    } else {
        format!("{new_id}.{extension}")
    };
    media
        .create(tx, new_id.as_str(), &stored_name, &data)
        .await?;

    let created_at = now_iso();
    sqlx::query(
        "INSERT INTO task_attachments (id, task_id, file_name, mime_type, size, stored_name, created_at)
         VALUES (?, (SELECT task_id FROM task_keys WHERE key = ?), ?, ?, ?, ?, ?)",
    )
    .bind(new_id.as_str())
    .bind(target_task_id.as_str())
    .bind(&row.file_name)
    .bind(&row.mime_type)
    .bind(row.size)
    .bind(&stored_name)
    .bind(&created_at)
    .execute(&mut **tx)
    .await?;

    Ok(Attachment {
        id: new_id.clone(),
        task_id: target_task_id.clone(),
        file_name: row.file_name,
        mime_type: row.mime_type,
        size: row.size,
        created_at,
        uri: attachment_uri(&new_id),
        missing: false,
        deleted_at: None,
    })
}

pub async fn copy_attachment(
    target: impl Into<WriteTarget<'_>>,
    media_dir: impl AsRef<Path>,
    id: &AttachmentId,
    target_task_id: &TaskKey,
) -> Result<Attachment> {
    let media = MediaStore::new(media_dir.as_ref());
    match target.into() {
        WriteTarget::Db(db) => {
            let mut tx = db.begin().await?;
            let value = copy_attachment_tx(&mut tx, &media, id, target_task_id).await?;
            tx.commit().await?;
            Ok(value)
        }
        WriteTarget::ArcDb(db) => {
            let mut tx = db.begin().await?;
            let value = copy_attachment_tx(&mut tx, &media, id, target_task_id).await?;
            tx.commit().await?;
            Ok(value)
        }
        WriteTarget::Tx(tx) => copy_attachment_tx(tx, &media, id, target_task_id).await,
    }
}

async fn purge_attachment_tx(
    tx: &mut Tx,
    media: &MediaStore,
    id: &AttachmentId,
) -> Result<PurgedAttachment> {
    let row = row_by_id(&mut *tx, id)
        .await?
        .filter(|row| row.deleted_at.is_some())
        .ok_or_else(|| AppError::missing(&DeletedAttachmentId::new(id.clone())))?;
    sqlx::query("DELETE FROM task_attachments WHERE id = ?")
        .bind(id.as_str())
        .execute(&mut **tx)
        .await?;
    media.schedule_delete(tx, &row.id, &row.stored_name).await?;
    Ok(PurgedAttachment {
        id: AttachmentId::parse(&row.id)?,
        task_id: TaskKey::new(row.task_id),
        file_name: row.file_name,
    })
}

pub async fn purge_attachment(
    target: impl Into<WriteTarget<'_>>,
    media_dir: impl AsRef<Path>,
    id: &AttachmentId,
) -> Result<PurgedAttachment> {
    let media = MediaStore::new(media_dir.as_ref());
    match target.into() {
        WriteTarget::Db(db) => {
            let mut tx = db.begin().await?;
            let value = purge_attachment_tx(&mut tx, &media, id).await?;
            tx.commit().await?;
            Ok(value)
        }
        WriteTarget::ArcDb(db) => {
            let mut tx = db.begin().await?;
            let value = purge_attachment_tx(&mut tx, &media, id).await?;
            tx.commit().await?;
            Ok(value)
        }
        WriteTarget::Tx(tx) => purge_attachment_tx(tx, &media, id).await,
    }
}
