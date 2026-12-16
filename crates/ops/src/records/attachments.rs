use crate::CommandOutcome;
use schemars::JsonSchema;

use serde::{Deserialize, Serialize};
use xboct_log_core::{
    Attachment, AttachmentCheck, AttachmentId, DeletedAttachment, IdempotencyKey, MovedAttachment,
    PurgedAttachment, Result, TaskKey, add_attachment_from_base64, add_attachment_from_path,
    copy_attachment, delete_attachment, list_attachments, list_deleted_attachments,
    move_attachment, purge_attachment, resolve_task_id, restore_attachment, verify_attachments,
};

use crate::{Ctx, Items, Kind, Op};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListInput {
    #[schemars(
        description = xboct_log_core::ATTACHMENT_TASK_ID
    )]
    pub task_id: TaskKey,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OptionalTaskInput {
    #[schemars(
        description = xboct_log_core::ATTACHMENT_TASK_ID
    )]
    #[serde(default)]
    pub task_id: Option<TaskKey>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddInput {
    #[schemars(
        description = xboct_log_core::ATTACHMENT_TASK_ID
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
        description = xboct_log_core::IDEMPOTENT_DESCRIPTION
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
        description = xboct_log_core::ATTACHMENT_TASK_ID
    )]
    pub task_id: TaskKey,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Created<Item> {
    pub item: Item,
}

pub struct AttachmentsList;

impl Op for AttachmentsList {
    const NAME: &'static str = "attachments_list";
    const SUMMARY: &'static str = "List the files attached to one task, without the ones deleted.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = ListInput;
    type Output = Items<Attachment>;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let media = ctx.config.resolved_media_dir();
            let items = list_attachments(&mut *ctx, &scope, &media, &input.task_id).await?;
            Ok(Items { items })
        })
        .await
    }
}

pub struct AttachmentsDeletedList;

impl Op for AttachmentsDeletedList {
    const NAME: &'static str = "attachments_deleted_list";
    const SUMMARY: &'static str = "List the soft-deleted attachments, newest deletion first.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = OptionalTaskInput;
    type Output = Items<DeletedAttachment>;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let media = ctx.config.resolved_media_dir();
            let items =
                list_deleted_attachments(&mut *ctx, &scope, &media, input.task_id.as_ref()).await?;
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
        crate::key_for_input::<Self, _>(ctx, input, input.force)
    }

    const NAME: &'static str = "attachments_add";

    const SUMMARY: &'static str = "Attach a file to a task.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = AddInput;
    type Output = Created<Attachment>;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let task_id = input.task_id.clone();
        async move { call.authorize_task_write(&task_id).await }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                let task_id = resolve_task_id(&mut *ctx, &input.task_id).await?;
                let media = ctx.config.resolved_media_dir();
                let item = match (&input.path, &input.content_base64) {
                    (Some(path), _) => {
                        add_attachment_from_path(&mut *ctx, &media, task_id.as_str(), path).await?
                    }
                    (None, Some(content)) => {
                        add_attachment_from_base64(
                            &mut *ctx,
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
                (__entries, __entities)
            },
        )
        .await
    }
}

pub struct AttachmentsDelete;

impl Op for AttachmentsDelete {
    const NAME: &'static str = "attachments_delete";
    const SUMMARY: &'static str =
        "Soft-delete one attachment of a task; it can be restored for 30 days.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = AttachmentInput;
    type Output = Attachment;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let id = input.attachment_id.clone();
        async move { call.authorize_attachment_write(&id).await }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async { delete_attachment(&mut *ctx, &input.attachment_id).await },
            move |output| {
                let __entries = vec![crate::effects::attachment(
                    &output.task_id,
                    &output.file_name,
                    output.id.as_str(),
                    false,
                )];
                let __entities = vec![xboct_log_core::Entity::Tasks];
                (__entries, __entities)
            },
        )
        .await
    }
}

pub struct AttachmentsRestore;

impl Op for AttachmentsRestore {
    const NAME: &'static str = "attachments_restore";
    const SUMMARY: &'static str = "Restore a soft-deleted attachment: it goes back to the task it was attached to, nothing is copied or moved.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = DeletedAttachmentInput;
    type Output = Attachment;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let id = input.attachment_id.clone();
        async move { call.authorize_attachment_write(&id).await }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                let media = ctx.config.resolved_media_dir();
                restore_attachment(&mut *ctx, &media, &input.attachment_id).await
            },
            move |output| {
                let __entries = vec![crate::effects::attachment(
                    &output.task_id,
                    &output.file_name,
                    output.id.as_str(),
                    true,
                )];
                let __entities = vec![xboct_log_core::Entity::Tasks];
                (__entries, __entities)
            },
        )
        .await
    }
}

pub struct AttachmentsMove;

impl Op for AttachmentsMove {
    const NAME: &'static str = "attachments_move";
    const SUMMARY: &'static str = "Move an attachment to another task.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = MoveInput;
    type Output = MovedAttachment;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let id = input.attachment_id.clone();
        let task_id = input.task_id.clone();
        async move {
            call.authorize_attachment_write(&id).await?;
            call.authorize_task_write(&task_id).await
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                let target = resolve_task_id(&mut *ctx, &input.task_id).await?;
                let media = ctx.config.resolved_media_dir();
                move_attachment(&mut *ctx, &media, &input.attachment_id, &target).await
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
                (activity, vec![xboct_log_core::Entity::Tasks])
            },
        )
        .await
    }
}

pub struct AttachmentsCopy;

impl Op for AttachmentsCopy {
    const NAME: &'static str = "attachments_copy";
    const SUMMARY: &'static str = "Copy an attachment to another task.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = MoveInput;
    type Output = Created<Attachment>;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let id = input.attachment_id.clone();
        let task_id = input.task_id.clone();
        async move {
            call.authorize_attachment_write(&id).await?;
            call.authorize_task_write(&task_id).await
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                let target = resolve_task_id(&mut *ctx, &input.task_id).await?;
                let media = ctx.config.resolved_media_dir();
                let item =
                    copy_attachment(&mut *ctx, &media, &input.attachment_id, &target).await?;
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
                (__entries, __entities)
            },
        )
        .await
    }
}

pub struct AttachmentsPurge;

impl Op for AttachmentsPurge {
    const NAME: &'static str = "attachments_purge";
    const SUMMARY: &'static str = "Remove a soft-deleted attachment for good.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = DeletedAttachmentInput;
    type Output = PurgedAttachment;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let id = input.attachment_id.clone();
        async move { call.authorize_attachment_write(&id).await }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                let media = ctx.config.resolved_media_dir();
                purge_attachment(&mut *ctx, &media, &input.attachment_id).await
            },
            move |output| {
                let __entries = vec![crate::effects::attachment(
                    &output.task_id,
                    &output.file_name,
                    output.id.as_str(),
                    false,
                )];
                let __entities = vec![xboct_log_core::Entity::Tasks];
                (__entries, __entities)
            },
        )
        .await
    }
}

pub struct AttachmentsVerify;

impl Op for AttachmentsVerify {
    const NAME: &'static str = "attachments_verify";
    const SUMMARY: &'static str = "Check the files of the attachments: which ones are still in the media folder and which ones are gone.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = OptionalTaskInput;
    type Output = AttachmentCheck;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let media = ctx.config.resolved_media_dir();
            verify_attachments(&mut *ctx, &scope, &media, input.task_id.as_ref()).await
        })
        .await
    }
}
