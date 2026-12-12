use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xboct_log_core::{
    Document, DocumentIdRef, DocumentKind, DocumentList, DocumentPatch, DocumentQuery,
    IdempotencyKey, PlanIdRef, Result, TextRevision, create_document, delete_document,
    link_document_to_plan, list_document_revisions, query_documents, require_document,
    resolve_document_id, resolve_plan_id, restore_document, unlink_document_from_plan,
    update_document,
};

use crate::{Ctx, Items, Kind, Op};

pub struct DocumentsList;

impl Op for DocumentsList {
    const NAME: &'static str = "documents_list";
    const SUMMARY: &'static str = "List working documents (ADRs, PRDs, architecture, research, workflow notes, guides, specs) across every project.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = DocumentQuery;
    type Output = DocumentList;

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
    const NAME: &'static str = "documents_get";
    const SUMMARY: &'static str = "Get one document by document_id: either the internal id or its project key 'PREFIX-DOC-NNN' (e.g. 'BRUL-DOC-1').";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = DocumentIdInput;
    type Output = Document;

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
        description = xboct_log_core::IDEMPOTENT_DESCRIPTION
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

    const NAME: &'static str = "documents_create";

    const SUMMARY: &'static str = "Create a document in a project with a kind and a Markdown body.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = CreateInput;
    type Output = Document;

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
    #[schemars(description = "Fields here override flat fields with the same name.")]
    #[serde(default)]
    pub patch: Option<DocumentPatch>,
    #[serde(flatten)]
    pub flat: DocumentPatch,
    pub expected_updated_at: Option<String>,
}

pub struct DocumentsUpdate;

impl Op for DocumentsUpdate {
    const NAME: &'static str = "documents_update";
    const SUMMARY: &'static str = "Patch a document's kind, title, body, status or source_file.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = UpdateInput;
    type Output = Document;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let UpdateInput {
            document_id,
            patch,
            flat,
            expected_updated_at,
        } = input;
        let patch = crate::merge_patch(flat, patch);
        let mut fields = Vec::new();
        if patch.kind.is_some() {
            fields.push("kind".to_string());
        }
        if patch.title.is_some() {
            fields.push("title".to_string());
        }
        if patch.body.is_some() {
            fields.push("body".to_string());
        }
        if patch.status.is_some() {
            fields.push("status".to_string());
        }
        if patch.source_file.is_set() {
            fields.push("source_file".to_string());
        }
        crate::change(
            async {
                let document_id = resolve_document_id(&ctx.db, &document_id).await?;
                update_document(
                    &ctx.db,
                    &document_id,
                    &patch,
                    expected_updated_at.as_deref(),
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
    const NAME: &'static str = "documents_delete";
    const SUMMARY: &'static str =
        "Soft-delete a document by document_id (internal id or 'PREFIX-DOC-NNN' key).";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DocumentIdInput;
    type Output = Document;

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
    const NAME: &'static str = "documents_restore";
    const SUMMARY: &'static str = "Restore a soft-deleted document by document_id (internal id or 'PREFIX-DOC-NNN' key) with its links and revisions.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DocumentIdInput;
    type Output = Document;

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

pub struct DocumentsRevisionsList;

impl Op for DocumentsRevisionsList {
    const NAME: &'static str = "documents_revisions_list";
    const SUMMARY: &'static str = "List the earlier body texts of a document, newest first.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DocumentIdInput;
    type Output = Items<TextRevision>;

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
    const NAME: &'static str = "plans_documents_list";
    const SUMMARY: &'static str = "List the documents linked to a plan.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = PlanDocumentsListInput;
    type Output = DocumentList;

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
    const NAME: &'static str = "plans_documents_link";
    const SUMMARY: &'static str = "Link a document to a plan.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = PlanDocumentInput;
    type Output = Document;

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
    const NAME: &'static str = "plans_documents_unlink";
    const SUMMARY: &'static str = "Remove a document link from a plan; the document stays.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = PlanDocumentInput;
    type Output = Document;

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
