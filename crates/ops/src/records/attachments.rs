use schemars::JsonSchema;

use serde::{Deserialize, Serialize};
use xboct_log_core::{
    Attachment, AttachmentCheck, AttachmentId, DeletedAttachment, IdempotencyKey, MovedAttachment,
    OpName, PurgedAttachment, TaskKey, add_attachment_from_base64, add_attachment_from_path,
    copy_attachment, delete_attachment, list_attachments, list_deleted_attachments,
    move_attachment, purge_attachment, resolve_task_id, restore_attachment, verify_attachments,
};

use crate::descriptions;
use crate::{Ctx, Items, Kind, Op, Result};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListInput {
    #[schemars(
        description = "Task id in the full 'PREFIX-NUMBER' form (e.g. 'LOG-82'); the prefix is matched case-insensitively, so 'log-82' works too. A bare task number (e.g. '82') is rejected: numbers are unique only inside a project, so resolve the project prefix first and pass 'LOG-82'. When nothing matches, the error suggests close ids."
    )]
    pub task_id: TaskKey,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OptionalTaskInput {
    #[schemars(
        description = "Task id in the full 'PREFIX-NUMBER' form (e.g. 'LOG-82'); the prefix is matched case-insensitively, so 'log-82' works too. A bare task number (e.g. '82') is rejected: numbers are unique only inside a project, so resolve the project prefix first and pass 'LOG-82'. When nothing matches, the error suggests close ids."
    )]
    #[serde(default)]
    pub task_id: Option<TaskKey>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddInput {
    #[schemars(
        description = "Task id in the full 'PREFIX-NUMBER' form (e.g. 'LOG-82'); the prefix is matched case-insensitively, so 'log-82' works too. A bare task number (e.g. '82') is rejected: numbers are unique only inside a project, so resolve the project prefix first and pass 'LOG-82'. When nothing matches, the error suggests close ids."
    )]
    pub task_id: TaskKey,
    #[schemars(description = "The name of the file as it should be shown, with its extension.")]
    pub filename: String,
    #[schemars(
        description = "A path to the file on the machine where the app runs. Use it instead of content_base64 when the file is already there."
    )]
    #[serde(default)]
    pub path: Option<String>,
    #[schemars(description = "The content of the file encoded as base64.")]
    #[serde(default)]
    pub content_base64: Option<String>,
    #[schemars(
        description = "Create a new record even when an identical one was created recently. Repeats within the idempotency window return the stored result by default."
    )]
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AttachmentInput {
    #[schemars(description = "The `id` of an attachment from attachments_list.")]
    pub attachment_id: AttachmentId,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeletedAttachmentInput {
    #[schemars(description = "The `id` of an attachment from attachments_deleted_list.")]
    pub attachment_id: AttachmentId,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveInput {
    #[schemars(
        description = "The `id` of an attachment from attachments_list or attachments_deleted_list."
    )]
    pub attachment_id: AttachmentId,
    #[schemars(
        description = "Task id in the full 'PREFIX-NUMBER' form (e.g. 'LOG-82'); the prefix is matched case-insensitively, so 'log-82' works too. A bare task number (e.g. '82') is rejected: numbers are unique only inside a project, so resolve the project prefix first and pass 'LOG-82'. When nothing matches, the error suggests close ids."
    )]
    pub task_id: TaskKey,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Created<Item> {
    pub item: Item,
}

pub struct AttachmentsList;

impl Op for AttachmentsList {
    const NAME: OpName = OpName::AttachmentsList;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = ListInput;
    type Output = Items<Attachment>;

    fn description() -> &'static str {
        descriptions::ATTACHMENTS_LIST
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let task_id = resolve_task_id(&ctx.db, input.task_id.as_str()).await?;
            let media = ctx.config.resolved_media_dir();
            let items = list_attachments(&ctx.db, &media, &task_id).await?;
            Ok(Items { items })
        })
        .await
    }
}

pub struct AttachmentsDeletedList;

impl Op for AttachmentsDeletedList {
    const NAME: OpName = OpName::AttachmentsDeletedList;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = OptionalTaskInput;
    type Output = Items<DeletedAttachment>;

    fn description() -> &'static str {
        descriptions::ATTACHMENTS_DELETED_LIST
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let task_id = match &input.task_id {
                Some(task_id) => Some(resolve_task_id(&ctx.db, task_id.as_str()).await?),
                None => None,
            };
            let media = ctx.config.resolved_media_dir();
            let items = list_deleted_attachments(&ctx.db, &media, task_id.as_ref()).await?;
            Ok(Items { items })
        })
        .await
    }
}

pub struct AttachmentsAdd;

impl Op for AttachmentsAdd {
    fn idempotency(
        ctx: &Ctx,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<Option<IdempotencyKey>>> + Send {
        let _ = ctx;
        crate::key_for_input::<Self, _>(input, input.force)
    }

    const NAME: OpName = OpName::AttachmentsAdd;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = AddInput;
    type Output = Created<Attachment>;

    fn description() -> &'static str {
        descriptions::ATTACHMENTS_ADD
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                let task_id = resolve_task_id(&ctx.db, input.task_id.as_str()).await?;
                let media = ctx.config.resolved_media_dir();
                let item = match (&input.path, &input.content_base64) {
                    (Some(path), _) => {
                        add_attachment_from_path(&ctx.db, &media, task_id.as_str(), path).await?
                    }
                    (None, Some(content)) => {
                        add_attachment_from_base64(
                            &ctx.db,
                            &media,
                            task_id.as_str(),
                            &input.filename,
                            content,
                        )
                        .await?
                    }
                    (None, None) => {
                        return Err(xboct_log_core::AppError::validation(
                            "give either path or content_base64",
                        ));
                    }
                };
                Ok(Created { item })
            },
            move |output| {
                let __entries = vec![crate::effects::attachment(
                    &output.item.task_id,
                    &output.item.file_name,
                    output.item.id.as_str(),
                    true,
                )];
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

pub struct AttachmentsDelete;

impl Op for AttachmentsDelete {
    const NAME: OpName = OpName::AttachmentsDelete;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = AttachmentInput;
    type Output = Attachment;

    fn description() -> &'static str {
        descriptions::ATTACHMENTS_DELETE
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async { delete_attachment(&ctx.db, &input.attachment_id).await },
            move |output| {
                let __entries = vec![crate::effects::attachment(
                    &output.task_id,
                    &output.file_name,
                    output.id.as_str(),
                    false,
                )];
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

pub struct AttachmentsRestore;

impl Op for AttachmentsRestore {
    const NAME: OpName = OpName::AttachmentsRestore;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = DeletedAttachmentInput;
    type Output = Attachment;

    fn description() -> &'static str {
        descriptions::ATTACHMENTS_RESTORE
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                let media = ctx.config.resolved_media_dir();
                restore_attachment(&ctx.db, &media, &input.attachment_id).await
            },
            move |output| {
                let __entries = vec![crate::effects::attachment(
                    &output.task_id,
                    &output.file_name,
                    output.id.as_str(),
                    true,
                )];
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

pub struct AttachmentsMove;

impl Op for AttachmentsMove {
    const NAME: OpName = OpName::AttachmentsMove;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = MoveInput;
    type Output = MovedAttachment;

    fn description() -> &'static str {
        descriptions::ATTACHMENTS_MOVE
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                let target = resolve_task_id(&ctx.db, input.task_id.as_str()).await?;
                let media = ctx.config.resolved_media_dir();
                move_attachment(&ctx.db, &media, &input.attachment_id, &target).await
            },
            move |output| {
                let activity = if output.was_deleted {
                    vec![crate::effects::attachment(
                        &output.item.task_id,
                        &output.item.file_name,
                        output.item.id.as_str(),
                        true,
                    )]
                } else {
                    vec![
                        crate::effects::attachment(
                            &output.previous_task_id,
                            &output.item.file_name,
                            output.item.id.as_str(),
                            false,
                        ),
                        crate::effects::attachment(
                            &output.item.task_id,
                            &output.item.file_name,
                            output.item.id.as_str(),
                            true,
                        ),
                    ]
                };
                Ok(crate::Change::changed(
                    output,
                    activity,
                    vec![xboct_log_core::Entity::Tasks],
                ))
            },
        )
        .await
    }
}

pub struct AttachmentsCopy;

impl Op for AttachmentsCopy {
    const NAME: OpName = OpName::AttachmentsCopy;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = MoveInput;
    type Output = Created<Attachment>;

    fn description() -> &'static str {
        descriptions::ATTACHMENTS_COPY
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                let target = resolve_task_id(&ctx.db, input.task_id.as_str()).await?;
                let media = ctx.config.resolved_media_dir();
                let item = copy_attachment(&ctx.db, &media, &input.attachment_id, &target).await?;
                Ok(Created { item })
            },
            move |output| {
                let __entries = vec![crate::effects::attachment(
                    &output.item.task_id,
                    &output.item.file_name,
                    output.item.id.as_str(),
                    true,
                )];
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

pub struct AttachmentsPurge;

impl Op for AttachmentsPurge {
    const NAME: OpName = OpName::AttachmentsPurge;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = DeletedAttachmentInput;
    type Output = PurgedAttachment;

    fn description() -> &'static str {
        descriptions::ATTACHMENTS_PURGE
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                let media = ctx.config.resolved_media_dir();
                purge_attachment(&ctx.db, &media, &input.attachment_id).await
            },
            move |output| {
                let __entries = vec![crate::effects::attachment(
                    &output.task_id,
                    &output.file_name,
                    output.id.as_str(),
                    false,
                )];
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

pub struct AttachmentsVerify;

impl Op for AttachmentsVerify {
    const NAME: OpName = OpName::AttachmentsVerify;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = OptionalTaskInput;
    type Output = AttachmentCheck;

    fn description() -> &'static str {
        descriptions::ATTACHMENTS_VERIFY
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let task_id = match &input.task_id {
                Some(task_id) => Some(resolve_task_id(&ctx.db, task_id.as_str()).await?),
                None => None,
            };
            let media = ctx.config.resolved_media_dir();
            verify_attachments(&ctx.db, &media, task_id.as_ref()).await
        })
        .await
    }
}
