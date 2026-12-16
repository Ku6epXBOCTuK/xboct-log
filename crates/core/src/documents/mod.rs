use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder};

use crate::{
    AppError, DocumentId, DocumentIdRef, DocumentKey, Limit, Offset, Overlay, PatchField, PlanId,
    ProjectId, Result, Sql, StableRef,
    fetch::{fetch_by_id, unexpected},
    query::{FieldSelection, OneOrList, Order, push_in_text, push_like},
    validate_limit, validate_offset,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DocumentKind {
    Adr,
    Prd,
    Architecture,
    Research,
    Workflow,
    Guide,
    Spec,
}

impl DocumentKind {
    pub const ALL: [Self; 7] = [
        Self::Adr,
        Self::Prd,
        Self::Architecture,
        Self::Research,
        Self::Workflow,
        Self::Guide,
        Self::Spec,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Adr => "adr",
            Self::Prd => "prd",
            Self::Architecture => "architecture",
            Self::Research => "research",
            Self::Workflow => "workflow",
            Self::Guide => "guide",
            Self::Spec => "spec",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DocumentStatus {
    Draft,
    Accepted,
    Superseded,
    Archived,
}

impl DocumentStatus {
    pub const ALL: [Self; 4] = [
        Self::Draft,
        Self::Accepted,
        Self::Superseded,
        Self::Archived,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Accepted => "accepted",
            Self::Superseded => "superseded",
            Self::Archived => "archived",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Document {
    pub id: DocumentId,
    pub project_id: String,
    pub number: i64,
    pub key: String,
    pub kind: DocumentKind,
    pub title: String,
    pub body: String,
    pub status: DocumentStatus,
    pub source_file: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub closed_at: Option<String>,
    pub deleted_at: Option<String>,
}

#[derive(Debug, Default, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocumentPatch {
    #[serde(default)]
    pub kind: Option<DocumentKind>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub status: Option<DocumentStatus>,
    #[serde(default)]
    #[schemars(
        description = "File or document the document came from; provenance only, never verified. null clears it."
    )]
    pub source_file: PatchField<String>,
}

impl Overlay for DocumentPatch {
    fn overlay(self, top: Self) -> Self {
        Self {
            kind: top.kind.or(self.kind),
            title: top.title.or(self.title),
            body: top.body.or(self.body),
            status: top.status.or(self.status),
            source_file: self.source_file.overlay(top.source_file),
        }
    }
}

fn default_document_limit() -> u32 {
    100
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentSort {
    Number,
    Key,
    Title,
    Kind,
    Status,
    CreatedAt,
    UpdatedAt,
    ClosedAt,
}

impl DocumentSort {
    fn descending_by_default(self) -> bool {
        matches!(self, Self::CreatedAt | Self::UpdatedAt | Self::ClosedAt)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct DocumentQuery {
    #[schemars(
        description = "Only documents of these projects: one project id or an array of them."
    )]
    pub project_id: Option<OneOrList<ProjectId>>,
    #[schemars(description = "Only documents of these kinds.")]
    pub kind: Option<OneOrList<DocumentKind>>,
    #[schemars(description = "Only documents with these statuses.")]
    pub status: Option<OneOrList<DocumentStatus>>,
    #[schemars(
        description = "Case-insensitive substring in title, key or source_file. The body is not searched."
    )]
    pub q: Option<String>,
    #[schemars(description = "Case-insensitive substring in the title.")]
    pub title: Option<String>,
    #[schemars(description = "Exact case-insensitive title.")]
    pub title_exact: Option<String>,
    #[schemars(description = "Case-insensitive substring in source_file.")]
    pub source_file: Option<String>,
    #[schemars(description = "Sort field. Defaults to number; date fields default to descending.")]
    pub sort: Option<DocumentSort>,
    #[schemars(description = "Sort direction; defaults to the sort field's natural direction.")]
    pub order: Option<Order>,
    #[schemars(description = "Return only soft-deleted documents. Overrides include_deleted.")]
    pub deleted_only: Option<bool>,
    #[schemars(
        description = "Fields to include in each item: a comma-separated string or an array of names. Supported fields: id, project_id, number, key, kind, title, body, short_body, status, source_file, created_at, updated_at, closed_at, deleted_at. Identity fields are always present; unknown names are ignored. Requesting 'body' also returns the full text."
    )]
    pub fields: Option<FieldSelection>,
    #[schemars(
        description = "Return the full body. By default each item carries short_body (first non-empty line, ~120 chars) instead."
    )]
    pub include_body: Option<bool>,
    #[schemars(
        description = "Include soft-deleted documents. By default they are hidden; with true the deleted_at field is populated."
    )]
    pub include_deleted: Option<bool>,
    #[schemars(
        description = "Maximum number of documents to return (default 100, max 1000). Combine with offset and the response total to paginate."
    )]
    #[serde(default = "default_document_limit")]
    pub limit: u32,
    #[serde(default)]
    pub offset: u32,
}

impl Default for DocumentQuery {
    fn default() -> Self {
        Self {
            project_id: None,
            kind: None,
            status: None,
            q: None,
            title: None,
            title_exact: None,
            source_file: None,
            sort: None,
            order: None,
            deleted_only: None,
            fields: None,
            include_body: None,
            include_deleted: None,
            limit: default_document_limit(),
            offset: 0,
        }
    }
}

impl DocumentQuery {
    pub(crate) fn pagination(&self) -> Result<(Limit, Offset)> {
        Ok((
            validate_limit(Some(i64::from(self.limit)), 100, 1000)?,
            validate_offset(Some(i64::from(self.offset)))?,
        ))
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct DocumentView {
    pub id: DocumentId,
    pub project_id: String,
    pub number: i64,
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<DocumentKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_body: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<DocumentStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deleted_at: Option<String>,
}

impl From<Document> for DocumentView {
    fn from(document: Document) -> Self {
        Self {
            id: document.id,
            project_id: document.project_id,
            number: document.number,
            key: document.key,
            kind: Some(document.kind),
            title: Some(document.title),
            body: Some(document.body),
            short_body: None,
            status: Some(document.status),
            source_file: document.source_file,
            created_at: Some(document.created_at),
            updated_at: Some(document.updated_at),
            closed_at: document.closed_at,
            deleted_at: document.deleted_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum DocumentListEntry {
    Full(Document),
    Projected(DocumentView),
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct DocumentList {
    pub items: Vec<DocumentListEntry>,
    pub total: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema, FromRow)]
pub struct TextRevision {
    pub id: i64,
    pub entity: String,
    pub entity_id: String,
    pub field: String,
    pub body: String,
    pub created_at: String,
}

#[derive(FromRow)]
struct DocumentRow {
    id: String,
    project_id: String,
    number: i64,
    key: String,
    kind: String,
    title: String,
    body: String,
    status: String,
    source_file: Option<String>,
    created_at: String,
    updated_at: String,
    closed_at: Option<String>,
    deleted_at: Option<String>,
}

impl TryFrom<DocumentRow> for Document {
    type Error = sqlx::Error;

    fn try_from(row: DocumentRow) -> sqlx::Result<Self> {
        let id = DocumentId::parse(&row.id).map_err(|error| unexpected(error.message()))?;
        let kind = DocumentKind::from_db(&row.kind).ok_or_else(|| {
            unexpected(format!("document {} has unknown kind {}", row.id, row.kind))
        })?;
        let status = DocumentStatus::from_db(&row.status).ok_or_else(|| {
            unexpected(format!(
                "document {} has unknown status {}",
                row.id, row.status
            ))
        })?;
        Ok(Document {
            id,
            project_id: row.project_id,
            number: row.number,
            key: row.key,
            kind,
            title: row.title,
            body: row.body,
            status,
            source_file: row.source_file,
            created_at: row.created_at,
            updated_at: row.updated_at,
            closed_at: row.closed_at,
            deleted_at: row.deleted_at,
        })
    }
}

pub async fn get_document_unscoped(mut sql: impl Sql, id: &DocumentId) -> Result<Option<Document>> {
    let mut conn = sql.conn().await?;
    let row = fetch_by_id::<DocumentRow, _>(
        sqlx::query(
            "SELECT documents.*, (SELECT key FROM document_keys WHERE document_id = documents.id) AS key
             FROM documents WHERE id = ?",
        )
        .bind(id.as_str()),
        &mut *conn,
    )
    .await?;
    row.map(Document::try_from).transpose().map_err(Into::into)
}

pub async fn get_document(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    id: &DocumentId,
) -> Result<Option<Document>> {
    let mut conn = sql.conn().await?;
    let mut qb = QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT documents.*, (SELECT key FROM document_keys WHERE document_id = documents.id) AS key
         FROM documents WHERE id = ",
    );
    qb.push_bind(id.as_str());
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::Document);
    let row: Option<DocumentRow> = qb.build_query_as().fetch_optional(&mut *conn).await?;
    Ok(row.map(Document::try_from).transpose()?)
}

pub async fn get_document_by_key(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    key: &DocumentKey,
) -> Result<Option<Document>> {
    let mut conn = sql.conn().await?;
    let resolved;
    let key_text = match StableRef::parse(key.as_str()) {
        Some(StableRef::Document(target)) => {
            resolved = target.resolve_document_key(&mut *conn).await?;
            match resolved {
                Some(current) => current,
                None => return Ok(None),
            }
        }
        _ => key.as_str().to_owned(),
    };
    let mut qb = QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT documents.*, (SELECT key FROM document_keys WHERE document_id = documents.id) AS key
         FROM documents WHERE id = (SELECT document_id FROM document_keys WHERE key = ",
    );
    qb.push_bind(key_text);
    qb.push(")");
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::Document);
    let row: Option<DocumentRow> = qb.build_query_as().fetch_optional(&mut *conn).await?;
    Ok(row.map(Document::try_from).transpose()?)
}

pub async fn resolve_document_id(
    mut sql: impl Sql + Send,
    scope: &crate::ReadScope,
    id: &DocumentIdRef,
) -> Result<DocumentId> {
    match id {
        DocumentIdRef::Uuid(id) => Ok(id.clone()),
        DocumentIdRef::Key(key) => {
            let document = get_document_by_key(&mut sql, scope, key)
                .await?
                .ok_or_else(|| AppError::not_found(format!("document {key} not found")))?;
            Ok(document.id)
        }
    }
}

pub async fn require_document(
    mut sql: impl Sql + Send,
    scope: &crate::ReadScope,
    id: &DocumentId,
) -> Result<Document> {
    let document = get_document(&mut sql, scope, id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("document {id} not found")))?;
    Ok(document)
}

pub(crate) async fn require_document_unscoped(
    mut sql: impl Sql + Send,
    id: &DocumentId,
) -> Result<Document> {
    let document = get_document_unscoped(&mut sql, id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("document {id} not found")))?;
    Ok(document)
}

pub async fn list_documents(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    project_id: Option<&str>,
) -> Result<Vec<Document>> {
    let mut conn = sql.conn().await?;
    let mut qb = QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT documents.*, (SELECT key FROM document_keys WHERE document_id = documents.id) AS key
         FROM documents WHERE deleted_at IS NULL",
    );
    if let Some(id) = project_id {
        qb.push(" AND project_id = ").push_bind(id.to_owned());
    }
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::Document);
    qb.push(" ORDER BY project_id, number");
    let rows: Vec<DocumentRow> = qb.build_query_as().fetch_all(&mut *conn).await?;
    let items = rows
        .into_iter()
        .map(Document::try_from)
        .collect::<sqlx::Result<Vec<_>>>()?;
    Ok(items)
}

mod query;
pub use query::{
    create_document, delete_document, documents_for_plan, link_document_to_plan,
    list_document_revisions, query_documents, restore_document, unlink_document_from_plan,
    update_document,
};

#[cfg(test)]
mod tests;
