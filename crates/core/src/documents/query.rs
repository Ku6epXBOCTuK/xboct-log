use super::*;
use crate::common::{NumberSequence, allocate_number_tx};
use crate::{DocumentsError, VersionedEntity};
use crate::{error::stale_version, linkify_stable_refs, require_version};

fn add_field(parsed: &mut Vec<String>, field: &str) {
    let field = field.trim();
    if field.is_empty() || parsed.iter().any(|known| known.as_str() == field) {
        return;
    }
    parsed.push(field.to_owned());
}

fn parse_document_fields(fields: Option<&FieldSelection>) -> Option<Vec<String>> {
    let fields = fields?;
    let mut parsed: Vec<String> = Vec::new();
    match fields {
        FieldSelection::Csv(raw) => {
            for field in raw.split(',') {
                add_field(&mut parsed, field);
            }
        }
        FieldSelection::List(values) => {
            for field in values {
                add_field(&mut parsed, field);
            }
        }
    }
    if parsed.is_empty() {
        None
    } else {
        Some(parsed)
    }
}

fn short_body(body: &str) -> String {
    let line = body
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim();
    let mut result: String = line.chars().take(120).collect();
    if line.chars().count() > 120 {
        result.push('…');
    }
    result
}

fn pick_document_fields(view: DocumentView, fields: Option<&[String]>) -> DocumentListEntry {
    let Some(fields) = fields else {
        return DocumentListEntry::Projected(view);
    };
    macro_rules! pick {
        ($($field:ident),* $(,)?) => {{
            let mut matched = false;
            $(
                if fields.iter().any(|name| name.as_str() == stringify!($field)) {
                    matched = true;
                }
            )*
            if !matched {
                return DocumentListEntry::Projected(view);
            }
            DocumentListEntry::Projected(DocumentView {
                $(
                    $field: if fields.iter().any(|name| name.as_str() == stringify!($field)) {
                        view.$field.clone()
                    } else {
                        None
                    },
                )*
                ..view
            })
        }};
    }
    pick!(
        kind,
        title,
        body,
        short_body,
        status,
        source_file,
        created_at,
        updated_at,
        closed_at,
        deleted_at,
    )
}

fn push_document_where(
    qb: &mut QueryBuilder<sqlx::Sqlite>,
    plan_id: Option<&PlanId>,
    query: &DocumentQuery,
    scope: &crate::ReadScope,
) {
    qb.push(" WHERE 1 = 1");
    scope.push_project_filter(qb, crate::access::ProjectColumn::DocumentAlias);
    if let Some(plan_id) = plan_id {
        qb.push(" AND pd.plan_id = ").push_bind(plan_id.as_str());
    }
    if let Some(projects) = &query.project_id {
        let values = projects.clone().into_vec();
        qb.push(" AND ");
        push_in_text(qb, "d.project_id COLLATE NOCASE", &values);
    }
    if let Some(kinds) = &query.kind {
        let values: Vec<&str> = kinds
            .clone()
            .into_vec()
            .iter()
            .map(|kind| kind.as_str())
            .collect();
        qb.push(" AND ");
        push_in_text(qb, "d.kind", &values);
    }
    if let Some(statuses) = &query.status {
        let values: Vec<&str> = statuses
            .clone()
            .into_vec()
            .iter()
            .map(|status| status.as_str())
            .collect();
        qb.push(" AND ");
        push_in_text(qb, "d.status", &values);
    }
    if let Some(term) = &query.q {
        qb.push(" AND (");
        push_like(qb, "ULOWER(d.title)", term);
        qb.push(" OR ");
        push_like(qb, "ULOWER(dk.key)", term);
        qb.push(" OR ");
        push_like(qb, "ULOWER(COALESCE(d.source_file, ''))", term);
        qb.push(")");
    }
    if let Some(title) = &query.title {
        qb.push(" AND ");
        push_like(qb, "ULOWER(d.title)", title);
    }
    if let Some(title) = &query.title_exact {
        qb.push(" AND ULOWER(d.title) = ")
            .push_bind(title.to_lowercase());
    }
    if let Some(source) = &query.source_file {
        qb.push(" AND ");
        push_like(qb, "ULOWER(COALESCE(d.source_file, ''))", source);
    }
    if query.deleted_only == Some(true) {
        qb.push(" AND d.deleted_at IS NOT NULL");
    } else if query.include_deleted != Some(true) {
        qb.push(" AND d.deleted_at IS NULL");
    }
}

fn push_document_order(qb: &mut QueryBuilder<sqlx::Sqlite>, query: &DocumentQuery) {
    let sort = query.sort.unwrap_or(DocumentSort::Number);
    let descending = query.order.map_or_else(
        || sort.descending_by_default(),
        |order| order == Order::Desc,
    );
    let direction = if descending { "DESC" } else { "ASC" };
    qb.push(" ORDER BY ");
    match sort {
        DocumentSort::Number => qb.push("d.number ").push(direction).push(", dk.key ASC"),
        DocumentSort::Key => qb.push("dk.key ").push(direction),
        DocumentSort::Title => qb.push("d.title ").push(direction).push(", dk.key ASC"),
        DocumentSort::Kind => qb.push("d.kind ").push(direction).push(", dk.key ASC"),
        DocumentSort::Status => qb
            .push("CASE d.status WHEN 'draft' THEN 0 WHEN 'accepted' THEN 1 WHEN 'superseded' THEN 2 WHEN 'archived' THEN 3 ELSE 99 END ")
            .push(direction)
            .push(", dk.key ASC"),
        DocumentSort::CreatedAt => qb.push("d.created_at ").push(direction).push(", dk.key ASC"),
        DocumentSort::UpdatedAt => qb.push("d.updated_at ").push(direction).push(", dk.key ASC"),
        DocumentSort::ClosedAt => qb
            .push("(d.closed_at IS NULL) ASC, d.closed_at ")
            .push(direction)
            .push(", dk.key ASC"),
    };
}

pub async fn query_documents(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    plan_id: Option<&PlanId>,
    query: &DocumentQuery,
) -> Result<DocumentList> {
    let mut conn = sql.conn().await?;
    let (limit, offset) = query.pagination()?;
    let fields = parse_document_fields(query.fields.as_ref());
    let include_body = query.include_body == Some(true)
        || fields
            .as_ref()
            .is_some_and(|fields| fields.iter().any(|field| field == "body"));

    let mut count = QueryBuilder::new(
        "SELECT COUNT(*) FROM documents d JOIN document_keys dk ON dk.document_id = d.id",
    );
    if plan_id.is_some() {
        count.push(" JOIN plan_documents pd ON pd.document_id = d.id");
    }
    push_document_where(&mut count, plan_id, query, scope);
    let total: i64 = count.build_query_scalar().fetch_one(&mut *conn).await?;

    let mut select = QueryBuilder::new(
        "SELECT d.*, (SELECT key FROM document_keys WHERE document_id = d.id) AS key
         FROM documents d JOIN document_keys dk ON dk.document_id = d.id",
    );
    if plan_id.is_some() {
        select.push(" JOIN plan_documents pd ON pd.document_id = d.id");
    }
    push_document_where(&mut select, plan_id, query, scope);
    push_document_order(&mut select, query);
    select
        .push(" LIMIT ")
        .push_bind(limit.get())
        .push(" OFFSET ")
        .push_bind(offset.get());
    let rows: Vec<DocumentRow> = select.build_query_as().fetch_all(&mut *conn).await?;
    let documents = rows
        .into_iter()
        .map(Document::try_from)
        .collect::<sqlx::Result<Vec<_>>>()?;

    let items = documents
        .into_iter()
        .map(|document| {
            let mut view = DocumentView::from(document);
            if include_body {
                view.short_body = None;
            } else {
                let preview = short_body(view.body.as_deref().unwrap_or_default());
                view.body = None;
                view.short_body = Some(preview);
            }
            Ok(pick_document_fields(view, fields.as_deref()))
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(DocumentList { items, total })
}

pub async fn create_document(
    mut sql: impl Sql,
    project_id: &str,
    kind: DocumentKind,
    title: &str,
    body: &str,
    source_file: Option<&str>,
) -> Result<Document> {
    let mut conn = sql.conn().await?;
    let project = crate::projects::project_by_id(&mut conn, project_id)
        .await?
        .ok_or_else(|| AppError::missing(&crate::ProjectId::new(project_id)))?;
    let title = title.trim();
    if title.is_empty() {
        return Err(DocumentsError::TitleRequired.into());
    }
    let id = DocumentId::generate();
    let now = crate::common::now_iso();
    let body = linkify_stable_refs(&mut *conn, body.trim()).await?;
    let number =
        allocate_number_tx(&mut *conn, NumberSequence::Document(project.id.as_str())).await?;
    sqlx::query(
        "INSERT INTO documents (id, project_id, number, kind, title, body, status,
                                source_file, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, 'draft', ?, ?, ?)",
    )
    .bind(id.as_str())
    .bind(project.id.as_str())
    .bind(number)
    .bind(kind.as_str())
    .bind(title)
    .bind(&body)
    .bind(source_file)
    .bind(&now)
    .bind(&now)
    .execute(&mut *conn)
    .await?;
    require_document_unscoped(&mut *conn, &id).await
}

pub async fn update_document(
    mut sql: impl Sql,
    id: &DocumentId,
    patch: &DocumentPatch,
    expected_updated_at: Option<&str>,
) -> Result<Document> {
    let mut conn = sql.conn().await?;
    let current = fetch_by_id::<DocumentRow, _>(
        sqlx::query(
            "SELECT documents.*, (SELECT key FROM document_keys WHERE document_id = documents.id) AS key
             FROM documents WHERE id = ?",
        )
        .bind(id.as_str()),
        &mut *conn,
    )
    .await?
    .ok_or_else(|| AppError::missing(id))?;
    let current = Document::try_from(current)?;
    if current.deleted_at.is_some() {
        return Err(AppError::missing(id));
    }
    require_version(
        VersionedEntity::document(id.to_string()),
        &current.updated_at,
        expected_updated_at,
    )?;

    let title = match &patch.title {
        Some(raw) => {
            let title = raw.trim();
            if title.is_empty() {
                return Err(DocumentsError::TitleRequired.into());
            }
            title.to_string()
        }
        None => current.title.clone(),
    };
    let body = patch
        .body
        .as_deref()
        .map(str::trim)
        .unwrap_or(&current.body)
        .to_string();
    let body = linkify_stable_refs(&mut *conn, &body).await?;
    let kind = patch.kind.unwrap_or(current.kind);
    let status = patch.status.unwrap_or(current.status);
    let source_file = if patch.source_file.is_set() {
        patch.source_file.get().cloned()
    } else {
        current.source_file.clone()
    };
    let now = crate::common::monotonic_now_iso(&current.updated_at);
    let closed_at = match status {
        DocumentStatus::Draft => None,
        _ => Some(current.closed_at.unwrap_or_else(|| now.clone())),
    };

    let written = sqlx::query(
        "UPDATE documents SET kind = ?, title = ?, body = ?, status = ?, source_file = ?,
                              closed_at = ?, updated_at = ?
         WHERE id = ? AND (? IS NULL OR updated_at = ?)",
    )
    .bind(kind.as_str())
    .bind(title)
    .bind(&body)
    .bind(status.as_str())
    .bind(source_file)
    .bind(closed_at)
    .bind(&now)
    .bind(id.as_str())
    .bind(expected_updated_at)
    .bind(expected_updated_at)
    .execute(&mut *conn)
    .await?;
    if let Some(expected) = expected_updated_at
        && written.rows_affected() == 0
    {
        return Err(stale_version(
            VersionedEntity::document(id.to_string()),
            expected,
        ));
    }
    if body != current.body {
        sqlx::query(
            "INSERT INTO text_revisions (entity, entity_id, field, body, created_at)
             VALUES ('document', ?, 'body', ?, ?)",
        )
        .bind(id.as_str())
        .bind(&current.body)
        .bind(&now)
        .execute(&mut *conn)
        .await?;
    }
    require_document_unscoped(&mut *conn, id).await
}

pub async fn delete_document(mut sql: impl Sql, id: &DocumentId) -> Result<Document> {
    let mut conn = sql.conn().await?;
    let current = require_document_unscoped(&mut *conn, id).await?;
    if current.deleted_at.is_some() {
        return Ok(current);
    }
    let id = current.id;
    let now = crate::common::now_iso();
    sqlx::query("UPDATE documents SET deleted_at = ?, updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(&now)
        .bind(id.as_str())
        .execute(&mut *conn)
        .await?;
    require_document_unscoped(&mut *conn, &id).await
}

pub async fn restore_document(mut sql: impl Sql, id: &DocumentId) -> Result<Document> {
    let mut conn = sql.conn().await?;
    let current = require_document_unscoped(&mut *conn, id).await?;
    if current.deleted_at.is_none() {
        return Ok(current);
    }
    let id = current.id;
    sqlx::query("UPDATE documents SET deleted_at = NULL WHERE id = ?")
        .bind(id.as_str())
        .execute(&mut *conn)
        .await?;
    require_document_unscoped(&mut *conn, &id).await
}

pub async fn list_document_revisions(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    id: &DocumentId,
) -> Result<Vec<TextRevision>> {
    let mut conn = sql.conn().await?;
    let document = require_document(&mut *conn, scope, id).await?;
    let rows = sqlx::query_as::<_, TextRevision>(
        "SELECT id, entity, entity_id, field, body, created_at FROM text_revisions
         WHERE entity = 'document' AND entity_id = ? ORDER BY id DESC",
    )
    .bind(document.id.as_str())
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows)
}

pub async fn link_document_to_plan(
    mut sql: impl Sql,
    plan_id: &PlanId,
    document_id: &DocumentId,
) -> Result<()> {
    let mut conn = sql.conn().await?;
    crate::plans::require_plan_unscoped(&mut *conn, plan_id).await?;
    require_document_unscoped(&mut *conn, document_id).await?;
    sqlx::query("INSERT OR IGNORE INTO plan_documents (plan_id, document_id) VALUES (?, ?)")
        .bind(plan_id.as_str())
        .bind(document_id.as_str())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn unlink_document_from_plan(
    mut sql: impl Sql,
    plan_id: &PlanId,
    document_id: &DocumentId,
) -> Result<()> {
    let mut conn = sql.conn().await?;
    require_document_unscoped(&mut *conn, document_id).await?;
    sqlx::query("DELETE FROM plan_documents WHERE plan_id = ? AND document_id = ?")
        .bind(plan_id.as_str())
        .bind(document_id.as_str())
        .execute(&mut *conn)
        .await?;
    Ok(())
}

pub async fn documents_for_plan(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    plan_id: &PlanId,
) -> Result<Vec<Document>> {
    let mut conn = sql.conn().await?;
    crate::plans::require_plan(&mut *conn, scope, plan_id).await?;
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT d.*, (SELECT key FROM document_keys WHERE document_id = d.id) AS key
         FROM plan_documents pd
         JOIN documents d ON d.id = pd.document_id
         WHERE pd.plan_id = ",
    );
    qb.push_bind(plan_id.as_str());
    qb.push(" AND d.deleted_at IS NULL");
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::DocumentAlias);
    qb.push(" ORDER BY d.project_id, d.number");
    let rows: Vec<DocumentRow> = qb.build_query_as().fetch_all(&mut *conn).await?;
    Ok(rows
        .into_iter()
        .map(Document::try_from)
        .collect::<sqlx::Result<Vec<_>>>()?)
}
