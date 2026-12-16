use crate::CommandOutcome;
use schemars::JsonSchema;

use serde::{Deserialize, Serialize};
use xboct_log_core::{Comment, CommentId, IdempotencyKey, Result, TaskKey};

use crate::{Ctx, Kind, Op};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListInput {
    pub task_id: TaskKey,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CommentList {
    pub items: Vec<Comment>,
    pub total: usize,
}

pub struct CommentsList;

impl Op for CommentsList {
    const NAME: &'static str = "tasks_comments_list";
    const SUMMARY: &'static str = "List the comments of a task, oldest first.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = ListInput;
    type Output = CommentList;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let items = xboct_log_core::list_comments(&mut *ctx, &scope, &input.task_id).await?;
            Ok(CommentList {
                total: items.len(),
                items,
            })
        })
        .await
    }
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddInput {
    pub task_id: TaskKey,
    #[schemars(
        description = xboct_log_core::COMMENT_BODY_DESCRIPTION
    )]
    pub body: String,
    #[schemars(
        description = xboct_log_core::IDEMPOTENT_DESCRIPTION
    )]
    #[serde(default)]
    pub force: bool,
}

pub struct CommentsAdd;

impl Op for CommentsAdd {
    fn idempotency(
        ctx: &Ctx,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<Option<IdempotencyKey>>> + Send {
        let _ = ctx;
        crate::key_for_input::<Self, _>(ctx, input, input.force)
    }

    const NAME: &'static str = "tasks_comments_add";

    const SUMMARY: &'static str = "Add a comment to a task.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = AddInput;
    type Output = Comment;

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
            async { xboct_log_core::add_comment(&mut *ctx, &input.task_id, &input.body).await },
            move |output| {
                let __entries = vec![crate::effects::task(
                    output.task_id.clone(),
                    crate::effects::strings(&["comments"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Comments];
                (__entries, __entities)
            },
        )
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditInput {
    #[schemars(description = "The `id` of a comment from tasks_comments_list.")]
    pub comment_id: CommentId,
    #[schemars(
        description = xboct_log_core::COMMENT_BODY_DESCRIPTION
    )]
    pub body: String,
}

pub struct CommentsEdit;

impl Op for CommentsEdit {
    const NAME: &'static str = "tasks_comments_edit";
    const SUMMARY: &'static str = "Edit the text of a comment by comment_id, the `id` field of an item from tasks_comments_list.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = EditInput;
    type Output = Comment;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let comment_id = input.comment_id.clone();
        async move { call.authorize_comment_write(&comment_id).await }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async { xboct_log_core::edit_comment(&mut *ctx, &input.comment_id, &input.body).await },
            move |output| {
                let __entries = vec![crate::effects::task(
                    output.task_id.clone(),
                    crate::effects::strings(&["comments"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Comments];
                (__entries, __entities)
            },
        )
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteInput {
    #[schemars(description = "The `id` of a comment from tasks_comments_list.")]
    pub comment_id: CommentId,
}

pub struct CommentsDelete;

impl Op for CommentsDelete {
    const NAME: &'static str = "tasks_comments_delete";
    const SUMMARY: &'static str =
        "Soft-delete a comment by comment_id, the `id` field of an item from tasks_comments_list.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DeleteInput;
    type Output = Comment;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let comment_id = input.comment_id.clone();
        async move { call.authorize_comment_write(&comment_id).await }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async { xboct_log_core::delete_comment(&mut *ctx, &input.comment_id).await },
            move |output| {
                let __entries = vec![crate::effects::task(
                    output.task_id.clone(),
                    crate::effects::strings(&["comments"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Comments];
                (__entries, __entities)
            },
        )
        .await
    }
}
