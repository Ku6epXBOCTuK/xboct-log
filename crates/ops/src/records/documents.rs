use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use xboct_log_core::{
    AppError, Document, DocumentIdRef, DocumentKind, DocumentList, DocumentPatch, DocumentQuery,
    IdempotencyKey, OpName, PlanIdRef, Result, TextRevision, create_document, delete_document,
    link_document_to_plan, list_deleted_documents, list_document_revisions, query_documents,
    require_document, resolve_document_id, resolve_plan_id, restore_document,
    unlink_document_from_plan, update_document,
};

use crate::{Ctx, EmptyInput, Items, Kind, Op};

pub struct DocumentsList;

impl Op for DocumentsList {
    const NAME: OpName = OpName::DocumentsList;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = DocumentQuery;
    type Output = DocumentList;

    fn description() -> &'static str {
        crate::descriptions::DOCUMENTS_LIST
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async { query_documents(&ctx.db, None, &input).await }).await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocumentIdInput {
    pub document_id: DocumentIdRef,
}

pub struct DocumentsGet;

impl Op for DocumentsGet {
    const NAME: OpName = OpName::DocumentsGet;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = DocumentIdInput;
    type Output = Document;

    fn description() -> &'static str {
        crate::descriptions::DOCUMENTS_GET
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let document_id = resolve_document_id(&ctx.db, &input.document_id).await?;
            require_document(&ctx.db, &document_id).await
        })
        .await
    }
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub project_id: String,
    pub kind: DocumentKind,
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    #[schemars(description = "Path of the markdown file this document was imported from.")]
    #[serde(default)]
    pub source_file: Option<String>,
    #[schemars(
        description = "Create a new record even when an identical one was created recently. Repeats within the idempotency window return the stored result by default."
    )]
    #[serde(default)]
    pub force: bool,
}

pub struct DocumentsCreate;

impl Op for DocumentsCreate {
    fn idempotency(
        ctx: &Ctx,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<Option<IdempotencyKey>>> + Send {
        let _ = ctx;
        crate::key_for_input::<Self, _>(input, input.force)
    }

    const NAME: OpName = OpName::DocumentsCreate;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = CreateInput;
    type Output = Document;

    fn description() -> &'static str {
        crate::descriptions::DOCUMENTS_CREATE
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let mut fields = crate::effects::strings(&["project_id", "kind", "title"]);
        if input.source_file.is_some() {
            fields.push("source_file".to_string());
        }
        crate::change(
            async {
                create_document(
                    &ctx.db,
                    &input.project_id,
                    input.kind,
                    &input.title,
                    input.body.as_deref().unwrap_or(""),
                    input.source_file.as_deref(),
                )
                .await
            },
            move |output| {
                let activity = vec![crate::effects::document(
                    &DocumentIdRef::from(output.id.clone()),
                    fields,
                    Vec::new(),
                )];
                Ok(crate::Change::changed(
                    output,
                    activity,
                    vec![xboct_log_core::Entity::Documents],
                ))
            },
        )
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub document_id: DocumentIdRef,
    #[serde(default)]
    pub patch: Option<Value>,
    #[serde(flatten)]
    pub flat: DocumentPatch,
    pub expected_updated_at: Option<String>,
}

pub struct DocumentsUpdate;

impl Op for DocumentsUpdate {
    const NAME: OpName = OpName::DocumentsUpdate;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = UpdateInput;
    type Output = Document;

    fn description() -> &'static str {
        crate::descriptions::DOCUMENTS_UPDATE
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let keys = ["kind", "title", "body", "status", "source_file"];
        let fields = match &input.patch {
            Some(value) => keys
                .iter()
                .filter(|key| value.get(**key).is_some_and(|v| !v.is_null()))
                .map(|key| (*key).to_string())
                .collect(),
            None => {
                let mut fields = Vec::new();
                if input.flat.kind.is_some() {
                    fields.push("kind".to_string());
                }
                if input.flat.title.is_some() {
                    fields.push("title".to_string());
                }
                if input.flat.body.is_some() {
                    fields.push("body".to_string());
                }
                if input.flat.status.is_some() {
                    fields.push("status".to_string());
                }
                if input.flat.source_file.is_some() {
                    fields.push("source_file".to_string());
                }
                fields
            }
        };
        crate::change(
            async {
                let patch: DocumentPatch = match input.patch {
                    Some(value) => serde_json::from_value(value)
                        .map_err(|error| AppError::validation(error.to_string()))?,
                    None => input.flat,
                };
                let document_id = resolve_document_id(&ctx.db, &input.document_id).await?;
                update_document(
                    &ctx.db,
                    &document_id,
                    &patch,
                    input.expected_updated_at.as_deref(),
                )
                .await
            },
            move |output| {
                let activity = vec![crate::effects::document(
                    &DocumentIdRef::from(output.id.clone()),
                    fields,
                    Vec::new(),
                )];
                Ok(crate::Change::changed(
                    output,
                    activity,
                    vec![xboct_log_core::Entity::Documents],
                ))
            },
        )
        .await
    }
}

pub struct DocumentsDelete;

impl Op for DocumentsDelete {
    const NAME: OpName = OpName::DocumentsDelete;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DocumentIdInput;
    type Output = Document;

    fn description() -> &'static str {
        crate::descriptions::DOCUMENTS_DELETE
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                let document_id = resolve_document_id(&ctx.db, &input.document_id).await?;
                delete_document(&ctx.db, &document_id).await
            },
            move |output| {
                let __entries = vec![crate::effects::document(
                    &DocumentIdRef::from(output.id.clone()),
                    crate::effects::strings(&["deleted_at"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Documents];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

pub struct DocumentsRestore;

impl Op for DocumentsRestore {
    const NAME: OpName = OpName::DocumentsRestore;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DocumentIdInput;
    type Output = Document;

    fn description() -> &'static str {
        crate::descriptions::DOCUMENTS_RESTORE
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                let document_id = resolve_document_id(&ctx.db, &input.document_id).await?;
                restore_document(&ctx.db, &document_id).await
            },
            move |output| {
                let __entries = vec![crate::effects::document(
                    &DocumentIdRef::from(output.id.clone()),
                    crate::effects::strings(&["deleted_at"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Documents];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

pub struct DocumentsDeletedList;

impl Op for DocumentsDeletedList {
    const NAME: OpName = OpName::DocumentsDeletedList;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = EmptyInput;
    type Output = Items<Document>;

    fn description() -> &'static str {
        crate::descriptions::DOCUMENTS_DELETED_LIST
    }

    async fn run(ctx: &Ctx, _input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            Ok(Items {
                items: list_deleted_documents(&ctx.db).await?,
            })
        })
        .await
    }
}

pub struct DocumentsRevisionsList;

impl Op for DocumentsRevisionsList {
    const NAME: OpName = OpName::DocumentsRevisionsList;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DocumentIdInput;
    type Output = Items<TextRevision>;

    fn description() -> &'static str {
        crate::descriptions::DOCUMENTS_REVISIONS_LIST
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let document_id = resolve_document_id(&ctx.db, &input.document_id).await?;
            Ok(Items {
                items: list_document_revisions(&ctx.db, &document_id).await?,
            })
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PlanDocumentsListInput {
    #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
    pub plan_id: PlanIdRef,
    #[serde(flatten)]
    pub query: DocumentQuery,
}

pub struct PlansDocumentsList;

impl Op for PlansDocumentsList {
    const NAME: OpName = OpName::PlansDocumentsList;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = PlanDocumentsListInput;
    type Output = DocumentList;

    fn description() -> &'static str {
        crate::descriptions::PLANS_DOCUMENTS_LIST
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
            query_documents(&ctx.db, Some(&plan_id), &input.query).await
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanDocumentInput {
    #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
    pub plan_id: PlanIdRef,
    pub document_id: DocumentIdRef,
}

pub struct PlansDocumentsLink;

impl Op for PlansDocumentsLink {
    const NAME: OpName = OpName::PlansDocumentsLink;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = PlanDocumentInput;
    type Output = Document;

    fn description() -> &'static str {
        crate::descriptions::PLANS_DOCUMENTS_LINK
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let plan_id = input.plan_id.clone();
        crate::change(
            async {
                let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
                let document_id = resolve_document_id(&ctx.db, &input.document_id).await?;
                link_document_to_plan(&ctx.db, &plan_id, &document_id).await?;
                require_document(&ctx.db, &document_id).await
            },
            move |output| {
                Ok(crate::Change::changed(
                    output,
                    vec![crate::effects::plan(
                        &plan_id,
                        crate::effects::strings(&["documents", "document_id"]),
                        Vec::new(),
                    )],
                    vec![xboct_log_core::Entity::Plans],
                ))
            },
        )
        .await
    }
}

pub struct PlansDocumentsUnlink;

impl Op for PlansDocumentsUnlink {
    const NAME: OpName = OpName::PlansDocumentsUnlink;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = PlanDocumentInput;
    type Output = Document;

    fn description() -> &'static str {
        crate::descriptions::PLANS_DOCUMENTS_UNLINK
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let plan_id = input.plan_id.clone();
        crate::change(
            async {
                let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
                let document_id = resolve_document_id(&ctx.db, &input.document_id).await?;
                unlink_document_from_plan(&ctx.db, &plan_id, &document_id).await?;
                require_document(&ctx.db, &document_id).await
            },
            move |output| {
                Ok(crate::Change::changed(
                    output,
                    vec![crate::effects::plan(
                        &plan_id,
                        crate::effects::strings(&["documents", "document_id"]),
                        Vec::new(),
                    )],
                    vec![xboct_log_core::Entity::Plans],
                ))
            },
        )
        .await
    }
}
