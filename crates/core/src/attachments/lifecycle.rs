use super::*;

pub async fn delete_attachment(mut sql: impl Sql, id: &AttachmentId) -> Result<Attachment> {
    let mut conn = sql.conn().await?;
    let row = row_by_id(&mut *conn, id)
        .await?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| AppError::not_found(format!("no attachment with the id {id}")))?;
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
        .ok_or_else(|| AppError::not_found(format!("no deleted attachment with the id {id}")))?;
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
    if tokio::fs::metadata(stored_path(media_dir, &row.id, &row.stored_name))
        .await
        .is_err()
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
        .ok_or_else(|| AppError::not_found(format!("the task {target} not found")))?;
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
        .ok_or_else(|| AppError::not_found(format!("no attachment with the id {id}")))?;
    check_target(&mut *conn, id, &row, target_task_id).await?;
    sqlx::query(
        "UPDATE task_attachments SET task_id = (SELECT task_id FROM task_keys WHERE key = ?), deleted_at = NULL
         WHERE id = ?",
    )
    .bind(target_task_id.as_str())
    .bind(id.as_str())
    .execute(&mut *conn)
    .await?;
    let missing = is_missing(media_dir, &row).await;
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

pub async fn copy_attachment(
    mut sql: impl Sql,
    media_dir: &Path,
    id: &AttachmentId,
    target_task_id: &TaskKey,
) -> Result<Attachment> {
    let mut conn = sql.conn().await?;
    let row = row_by_id(&mut *conn, id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("no attachment with the id {id}")))?;
    check_target(&mut *conn, id, &row, target_task_id).await?;
    let source = stored_path(media_dir, &row.id, &row.stored_name);
    let data = match tokio::fs::read(&source).await {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(AppError::not_found(format!(
                "the file {} of the attachment {id} is gone from the media folder, there is nothing to copy",
                row.file_name
            )));
        }
        Err(error) => return Err(error.into()),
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
    write_stored_file(media_dir, new_id.as_str(), &stored_name, &data).await?;

    let created_at = now_iso();
    let inserted = sqlx::query(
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
    .execute(&mut *conn)
    .await;
    if let Err(error) = inserted {
        let _ = tokio::fs::remove_file(stored_path(media_dir, new_id.as_str(), &stored_name)).await;
        return Err(error.into());
    }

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

pub async fn purge_attachment(
    mut sql: impl Sql,
    media_dir: &Path,
    id: &AttachmentId,
) -> Result<PurgedAttachment> {
    let mut conn = sql.conn().await?;
    let row = row_by_id(&mut *conn, id)
        .await?
        .filter(|row| row.deleted_at.is_some())
        .ok_or_else(|| AppError::not_found(format!("no deleted attachment with the id {id}")))?;
    let path = stored_path(media_dir, &row.id, &row.stored_name);
    let file_removed = tokio::fs::metadata(&path).await.is_ok();
    if file_removed {
        let _ = tokio::fs::remove_file(&path).await;
    }
    sqlx::query("DELETE FROM task_attachments WHERE id = ?")
        .bind(id.as_str())
        .execute(&mut *conn)
        .await?;
    Ok(PurgedAttachment {
        id: AttachmentId::parse(&row.id)?,
        task_id: TaskKey::new(row.task_id),
        file_name: row.file_name,
        file_removed,
    })
}
