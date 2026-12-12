use super::*;

pub async fn list_attachments(
    mut sql: impl Sql,
    media_dir: &Path,
    task_id: &TaskKey,
) -> Result<Vec<Attachment>> {
    let mut conn = sql.conn().await?;
    with_missing(media_dir, rows_of(&mut *conn, Some(task_id)).await?).await
}

pub async fn list_all_attachments(mut sql: impl Sql, media_dir: &Path) -> Result<Vec<Attachment>> {
    let mut conn = sql.conn().await?;
    with_missing(media_dir, rows_of(&mut *conn, None).await?).await
}

pub async fn list_deleted_attachments(
    mut sql: impl Sql,
    media_dir: &Path,
    task_id: Option<&TaskKey>,
) -> Result<Vec<DeletedAttachment>> {
    let mut conn = sql.conn().await?;
    let mut items = Vec::new();
    for (row, task_title) in deleted_rows_of(&mut *conn, task_id).await? {
        let missing = is_missing(media_dir, &row).await;
        items.push(DeletedAttachment {
            attachment: to_attachment(&row, missing)?,
            task_title,
        });
    }
    Ok(items)
}

pub async fn attachment_by_id(
    mut sql: impl Sql,
    media_dir: &Path,
    id: &AttachmentId,
) -> Result<Option<Attachment>> {
    let mut conn = sql.conn().await?;
    let Some(row) = row_by_id(&mut *conn, id).await? else {
        return Ok(None);
    };
    let missing = is_missing(media_dir, &row).await;
    Ok(Some(to_attachment(&row, missing)?))
}

pub async fn verify_attachments(
    mut sql: impl Sql,
    media_dir: &Path,
    task_id: Option<&TaskKey>,
) -> Result<AttachmentCheck> {
    let mut conn = sql.conn().await?;
    let mut check = AttachmentCheck::default();
    for item in with_missing(media_dir, rows_of(&mut *conn, task_id).await?).await? {
        if item.missing {
            check.missing.push(item);
        } else {
            check.ok.push(item);
        }
    }
    Ok(check)
}
