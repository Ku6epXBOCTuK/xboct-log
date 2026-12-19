use std::{fmt, future::Future, pin::Pin, sync::LazyLock};

use serde_json::Value;
use xboct_log_core::{ActivitySource, AppError, MissingEntity, Result, ToolDoc};

use crate::{
    Call, Ctx, Op, OpInfo, entities, middleware, pipeline, records, schema_of, validation,
};

struct OperationName<'a>(&'a str);

impl fmt::Display for OperationName<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl MissingEntity for OperationName<'_> {
    const ENTITY: &'static str = "operation";
}

mod generated_docs {
    include!(concat!(env!("OUT_DIR"), "/tool_docs.rs"));
}

pub const DOCUMENTED_NAMES: &[&str] = generated_docs::NAMES;

type Invoke<'a> = Pin<Box<dyn Future<Output = Result<Value>> + Send + 'a>>;

pub struct Operation {
    pub name: &'static str,
    pub info: OpInfo,
    pub input_schema: fn() -> Value,
    pub output_schema: fn() -> Value,
    pub invoke: for<'a> fn(&'a Ctx, Value) -> Invoke<'a>,
    pub invoke_in: for<'a, 'b> fn(&'a mut Call<'b>, Value) -> Invoke<'a>,
}

impl Operation {
    pub fn of<O: Op + 'static>() -> Self {
        Self {
            name: O::NAME,
            info: OpInfo {
                name: O::NAME,
                kind: O::KIND,
                scope: O::SCOPE,
                access: O::ACCESS,
                mcp: O::MCP,
                webhook: O::WEBHOOK,
                lazy: O::LAZY,
                doc: ToolDoc {
                    summary: O::SUMMARY,
                    body: generated_docs::body(O::NAME),
                },
            },
            input_schema: schema_of::<O::Input>,
            output_schema: schema_of::<O::Output>,
            invoke: invoke::<O>,
            invoke_in: invoke_in::<O>,
        }
    }
}

fn invoke<O: Op + 'static>(ctx: &Ctx, input: Value) -> Invoke<'_> {
    Box::pin(async move {
        let parsed = validation::parse_input::<O>(O::NAME, input)?;
        let mut value = pipeline::execute::<O>(ctx, parsed).await?;
        if ctx.meta.source == ActivitySource::Mcp {
            middleware::mcp_response(&mut value);
        }
        Ok(value)
    })
}

fn invoke_in<'a, 'b, O: Op + 'static>(call: &'a mut Call<'b>, input: Value) -> Invoke<'a> {
    Box::pin(async move {
        let parsed = validation::parse_input::<O>(O::NAME, input)?;
        let mut value = pipeline::execute_in::<O>(call, parsed).await?;
        if call.meta.source == ActivitySource::Mcp {
            middleware::mcp_response(&mut value);
        }
        Ok(value)
    })
}

pub static OPERATIONS: LazyLock<Vec<Operation>> = LazyLock::new(|| {
    vec![
        Operation::of::<records::activity::TasksHistory>(),
        Operation::of::<records::activity::ActivitiesList>(),
        Operation::of::<records::request_log::RequestLogList>(),
        Operation::of::<records::request_log::RequestLogExport>(),
        Operation::of::<records::attachments::AttachmentsList>(),
        Operation::of::<records::attachments::AttachmentsDeletedList>(),
        Operation::of::<records::attachments::AttachmentsAdd>(),
        Operation::of::<records::attachments::AttachmentsDelete>(),
        Operation::of::<records::attachments::AttachmentsRestore>(),
        Operation::of::<records::attachments::AttachmentsMove>(),
        Operation::of::<records::attachments::AttachmentsCopy>(),
        Operation::of::<records::attachments::AttachmentsPurge>(),
        Operation::of::<records::attachments::AttachmentsVerify>(),
        Operation::of::<entities::backups::BackupCreate>(),
        Operation::of::<entities::batch::XboctLogBatch>(),
        Operation::of::<entities::backups::BackupListOp>(),
        Operation::of::<entities::backups::BackupsInspect>(),
        Operation::of::<entities::backups::BackupsRestore>(),
        Operation::of::<entities::tasks::TasksAddBlocker>(),
        Operation::of::<entities::tasks::TasksRemoveBlocker>(),
        Operation::of::<entities::tasks::TasksAddLink>(),
        Operation::of::<entities::tasks::TasksRemoveLink>(),
        Operation::of::<records::comments::CommentsList>(),
        Operation::of::<records::comments::CommentsAdd>(),
        Operation::of::<records::comments::CommentsEdit>(),
        Operation::of::<records::comments::CommentsDelete>(),
        Operation::of::<entities::tasks::TasksOptions>(),
        Operation::of::<entities::projects::ProjectsList>(),
        Operation::of::<entities::projects::ProjectsGet>(),
        Operation::of::<entities::projects::ProjectsCreate>(),
        Operation::of::<entities::projects::ProjectsUpdate>(),
        Operation::of::<entities::webhooks::WebhookTokensCreate>(),
        Operation::of::<entities::webhooks::WebhookTokensList>(),
        Operation::of::<entities::webhooks::WebhookTokensRevoke>(),
        Operation::of::<entities::tasks::TasksRevisionsList>(),
        Operation::of::<entities::scopes::ScopesList>(),
        Operation::of::<entities::scopes::ScopesGet>(),
        Operation::of::<entities::scopes::ScopesProjectIds>(),
        Operation::of::<entities::scopes::ScopesCreate>(),
        Operation::of::<entities::scopes::ScopesUpdate>(),
        Operation::of::<entities::scopes::ScopesDelete>(),
        Operation::of::<entities::shape::DataShapeOp>(),
        Operation::of::<entities::tasks::TasksStats>(),
        Operation::of::<entities::tasks::TasksList>(),
        Operation::of::<entities::tasks::TasksDeletedList>(),
        Operation::of::<entities::tasks::TasksGetMany>(),
        Operation::of::<entities::tasks::TasksGet>(),
        Operation::of::<entities::tasks::TasksCreate>(),
        Operation::of::<entities::tasks::TasksCreateMany>(),
        Operation::of::<entities::tasks::TasksUpdate>(),
        Operation::of::<entities::tasks::TasksUpdateMany>(),
        Operation::of::<entities::tasks::TasksClose>(),
        Operation::of::<entities::tasks::TasksCloseMany>(),
        Operation::of::<entities::tasks::TasksDelete>(),
        Operation::of::<entities::tasks::TasksRestore>(),
        Operation::of::<entities::tasks::TasksMove>(),
        Operation::of::<records::tags::TagsList>(),
        Operation::of::<records::tags::TagsDictionary>(),
        Operation::of::<records::tags::TagsInventory>(),
        Operation::of::<records::tags::TagsCreate>(),
        Operation::of::<records::tags::TagsUpdate>(),
        Operation::of::<records::tags::TagsRename>(),
        Operation::of::<entities::assignees::AssigneesList>(),
        Operation::of::<entities::assignees::AssigneesCreate>(),
        Operation::of::<entities::assignees::AssigneesRename>(),
        Operation::of::<entities::assignees::AssigneesDelete>(),
        Operation::of::<entities::plans::PlansList>(),
        Operation::of::<entities::plans::PlansGet>(),
        Operation::of::<entities::plans::PlansCreate>(),
        Operation::of::<entities::plans::PlansUpdate>(),
        Operation::of::<entities::plans::PlansDelete>(),
        Operation::of::<entities::plans::PlansRestore>(),
        Operation::of::<entities::plans::PlansItemsAdd>(),
        Operation::of::<entities::plans::PlansItemsList>(),
        Operation::of::<entities::plans::PlansItemsRemove>(),
        Operation::of::<entities::plans::PlansReorder>(),
        Operation::of::<entities::plans::PlansNotesList>(),
        Operation::of::<entities::plans::PlansNotesAdd>(),
        Operation::of::<entities::plans::PlansNotesEdit>(),
        Operation::of::<entities::plans::PlansNotesDelete>(),
        Operation::of::<entities::plans::PlansNotesRestore>(),
        Operation::of::<entities::plans::PlansNotesDeletedList>(),
        Operation::of::<entities::plans::PlansNotesRevisionsList>(),
        Operation::of::<records::documents::DocumentsList>(),
        Operation::of::<records::documents::DocumentsGet>(),
        Operation::of::<records::documents::DocumentsCreate>(),
        Operation::of::<records::documents::DocumentsUpdate>(),
        Operation::of::<records::documents::DocumentsDelete>(),
        Operation::of::<records::documents::DocumentsRestore>(),
        Operation::of::<records::documents::DocumentsRevisionsList>(),
        Operation::of::<records::documents::PlansDocumentsList>(),
        Operation::of::<records::documents::PlansDocumentsLink>(),
        Operation::of::<records::documents::PlansDocumentsUnlink>(),
        Operation::of::<entities::hooks::HookClose>(),
    ]
});

pub fn metadata() -> Vec<OpInfo> {
    OPERATIONS.iter().map(|op| op.info.clone()).collect()
}

pub struct OperationSchema {
    pub input: Value,
    pub output: Value,
}

pub fn operation_schema(name: &str) -> Option<OperationSchema> {
    OPERATIONS
        .iter()
        .find(|op| op.name == name)
        .map(|op| OperationSchema {
            input: (op.input_schema)(),
            output: (op.output_schema)(),
        })
}

pub fn tool_schema(name: &str) -> Option<(Value, Value)> {
    OPERATIONS
        .iter()
        .find(|op| op.info.mcp && op.name == name)
        .map(|op| ((op.input_schema)(), (op.output_schema)()))
}

pub fn operation(name: &str) -> Option<&'static Operation> {
    OPERATIONS.iter().find(|op| op.name == name)
}

pub fn has_operation(name: &str) -> bool {
    operation(name).is_some()
}

pub fn is_command(name: &str) -> bool {
    operation(name).is_some_and(|op| op.info.kind == crate::Kind::Command)
}

pub async fn dispatch(ctx: &Ctx, name: &str, input: Value) -> Result<Value> {
    let Some(op) = OPERATIONS.iter().find(|op| op.name == name) else {
        return Err(AppError::missing(&OperationName(name)));
    };
    (op.invoke)(ctx, input).await
}
