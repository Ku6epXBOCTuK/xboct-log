use super::*;
use sqlx::QueryBuilder;

async fn scoped_rows(
    conn: &mut sqlx::SqliteConnection,
    scope: &crate::ReadScope,
    task_id: Option<&TaskKey>,
) -> Result<Vec<Row>> {
    let sql = if task_id.is_some() {
        concat!(
            "SELECT ",
            columns!(),
            " FROM task_attachments a JOIN tasks t ON t.id = a.task_id
             WHERE t.id = (SELECT task_id FROM task_keys WHERE key = "
        )
    } else {
        concat!(
            "SELECT ",
            columns!(),
            " FROM task_attachments a JOIN tasks t ON t.id = a.task_id
             JOIN task_keys tk ON tk.task_id = t.id WHERE a.deleted_at IS NULL"
        )
    };
    let mut qb = QueryBuilder::<sqlx::Sqlite>::new(sql);
    if let Some(task_id) = task_id {
        qb.push_bind(task_id.as_str());
        qb.push(") AND a.deleted_at IS NULL");
    }
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    if task_id.is_some() {
        qb.push(" ORDER BY a.created_at ASC, a.id ASC");
    } else {
        qb.push(" ORDER BY tk.key ASC, a.created_at ASC");
    }
    qb.build_query_as::<Row>()
        .fetch_all(&mut *conn)
        .await
        .map_err(AppError::from)
}

pub async fn list_attachments(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    media_dir: &Path,
    task_id: &TaskKey,
) -> Result<Vec<Attachment>> {
    let mut conn = sql.conn().await?;
    let task_id = crate::resolve_task_id_scoped(&mut *conn, scope, task_id).await?;
    let rows = scoped_rows(&mut conn, scope, Some(&task_id)).await?;
    with_missing(&MediaStore::new(media_dir), rows).await
}

pub async fn list_all_attachments(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    media_dir: &Path,
) -> Result<Vec<Attachment>> {
    let mut conn = sql.conn().await?;
    let rows = scoped_rows(&mut conn, scope, None).await?;
    with_missing(&MediaStore::new(media_dir), rows).await
}

pub async fn list_deleted_attachments(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    media_dir: &Path,
    task_id: Option<&TaskKey>,
) -> Result<Vec<DeletedAttachment>> {
    let mut conn = sql.conn().await?;
    let task_id = match task_id {
        Some(task_id) => Some(crate::resolve_task_id_scoped(&mut *conn, scope, task_id).await?),
        None => None,
    };
    let mut qb = QueryBuilder::<sqlx::Sqlite>::new(concat!(
        "SELECT ",
        columns!(),
        ", t.title AS task_title FROM task_attachments a
         JOIN tasks t ON t.id = a.task_id WHERE a.deleted_at IS NOT NULL"
    ));
    if let Some(task_id) = &task_id {
        qb.push(" AND t.id = (SELECT task_id FROM task_keys WHERE key = ")
            .push_bind(task_id.as_str())
            .push(")");
    }
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    qb.push(" ORDER BY a.deleted_at DESC, a.id ASC");
    let rows: Vec<DeletedRow> = qb.build_query_as().fetch_all(&mut *conn).await?;
    let media = MediaStore::new(media_dir);
    let mut items = Vec::new();
    for row in rows {
        let missing = is_missing(&media, &row.row).await;
        items.push(DeletedAttachment {
            attachment: to_attachment(&row.row, missing)?,
            task_title: row.task_title,
        });
    }
    Ok(items)
}

pub async fn attachment_by_id(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    media_dir: &Path,
    id: &AttachmentId,
) -> Result<Option<Attachment>> {
    let mut conn = sql.conn().await?;
    let mut qb = QueryBuilder::<sqlx::Sqlite>::new(concat!(
        "SELECT ",
        columns!(),
        " FROM task_attachments a JOIN tasks t ON t.id = a.task_id WHERE a.id = "
    ));
    qb.push_bind(id.as_str());
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    let row: Option<Row> = qb.build_query_as().fetch_optional(&mut *conn).await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let missing = is_missing(&MediaStore::new(media_dir), &row).await;
    Ok(Some(to_attachment(&row, missing)?))
}

pub async fn verify_attachments(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    media_dir: &Path,
    task_id: Option<&TaskKey>,
) -> Result<AttachmentCheck> {
    let mut conn = sql.conn().await?;
    let task_id = match task_id {
        Some(task_id) => Some(crate::resolve_task_id_scoped(&mut *conn, scope, task_id).await?),
        None => None,
    };
    let rows = scoped_rows(&mut conn, scope, task_id.as_ref()).await?;
    let mut check = AttachmentCheck::default();
    for item in with_missing(&MediaStore::new(media_dir), rows).await? {
        if item.missing {
            check.missing.push(item);
        } else {
            check.ok.push(item);
        }
    }
    Ok(check)
}
