use super::*;
use crate::CommandOutcome;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkInput {
    #[schemars(
        description = xboct_log_core::TASK_ID_SOURCE
    )]
    pub task_id: TaskKey,
    #[schemars(
        description = "Link type: 'relates_to' is symmetric (one record, visible from both tasks) and does not gate completion; use tasks_add_blocker when one task cannot close until the other lands. 'duplicates' is directed (id duplicates target)."
    )]
    pub link_type: LinkKindInput,
    #[serde(rename = "target")]
    #[schemars(
        description = xboct_log_core::TASK_ID_TARGET
    )]
    pub other_task_id: TaskKey,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BlockerInput {
    #[schemars(
        description = xboct_log_core::TASK_ID_BLOCKED
    )]
    pub task_id: TaskKey,
    #[schemars(
        description = xboct_log_core::TASK_ID_BLOCKING
    )]
    pub blocked_by: TaskKey,
}

fn field_of(kind: LinkKindInput) -> TaskField {
    match kind {
        LinkKindInput::RelatesTo => TaskField::RelatesTo,
        LinkKindInput::Duplicates => TaskField::Duplicates,
    }
}

fn link_of(kind: LinkKindInput) -> LinkType {
    match kind {
        LinkKindInput::RelatesTo => LinkType::RelatesTo,
        LinkKindInput::Duplicates => LinkType::Duplicates,
    }
}

pub struct TasksAddLink;

impl Op for TasksAddLink {
    const NAME: &'static str = "tasks_add_link";
    const SUMMARY: &'static str = "Add a typed link between two tasks.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = LinkInput;
    type Output = Linked;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let task_id = input.task_id.clone();
        let target = input.other_task_id.clone();
        async move {
            call.authorize_task_write(&task_id).await?;
            call.authorize_task_write(&target).await
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let field = field_of(input.link_type);
        crate::change_with(
            async {
                let outcome = add_link_outcome(
                    &mut *ctx,
                    link_of(input.link_type),
                    &input.task_id,
                    &input.other_task_id,
                    &input.task_id,
                )
                .await?;
                let scope = ctx.read_scope();
                link_report(&mut *ctx, &scope, &input.task_id, field, outcome, None).await
            },
            |output| {
                (
                    link_effects(&output.task.id, field, &output.changes, &output.released),
                    vec![Entity::Tasks],
                )
            },
        )
        .await
    }
}

pub struct TasksRemoveLink;

impl Op for TasksRemoveLink {
    const NAME: &'static str = "tasks_remove_link";
    const SUMMARY: &'static str = "Remove a relates_to or duplicates link between two tasks.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = LinkInput;
    type Output = Linked;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let task_id = input.task_id.clone();
        let target = input.other_task_id.clone();
        async move {
            call.authorize_task_write(&task_id).await?;
            call.authorize_task_write(&target).await
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let field = field_of(input.link_type);
        crate::change_with(
            async {
                let outcome = remove_link_outcome(
                    &mut *ctx,
                    link_of(input.link_type),
                    &input.task_id,
                    &input.other_task_id,
                    &input.task_id,
                )
                .await?;
                let scope = ctx.read_scope();
                link_report(&mut *ctx, &scope, &input.task_id, field, outcome, None).await
            },
            |output| {
                (
                    link_effects(&output.task.id, field, &output.changes, &output.released),
                    vec![Entity::Tasks],
                )
            },
        )
        .await
    }
}

pub struct TasksAddBlocker;

impl Op for TasksAddBlocker {
    const NAME: &'static str = "tasks_add_blocker";
    const SUMMARY: &'static str = "Link two tasks: the task `task_id` becomes blocked by the task `blocked_by` (that is the blocker).";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = BlockerInput;
    type Output = Linked;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let task_id = input.task_id.clone();
        let blocker = input.blocked_by.clone();
        async move {
            call.authorize_task_write(&task_id).await?;
            call.authorize_task_write(&blocker).await
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                let outcome = add_link_outcome(
                    &mut *ctx,
                    LinkType::Blocks,
                    &input.blocked_by,
                    &input.task_id,
                    &input.task_id,
                )
                .await?;
                let scope = ctx.read_scope();
                link_report(
                    &mut *ctx,
                    &scope,
                    &input.task_id,
                    TaskField::BlockedBy,
                    outcome,
                    Some(&input.task_id),
                )
                .await
            },
            |output| {
                (
                    link_effects(
                        &output.task.id,
                        TaskField::BlockedBy,
                        &output.changes,
                        &output.released,
                    ),
                    vec![Entity::Tasks],
                )
            },
        )
        .await
    }
}

pub struct TasksRemoveBlocker;

impl Op for TasksRemoveBlocker {
    const NAME: &'static str = "tasks_remove_blocker";
    const SUMMARY: &'static str = "Remove a blocking link that was recorded by mistake: the task `task_id` is no longer blocked by the task `blocked_by`.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = BlockerInput;
    type Output = Linked;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let task_id = input.task_id.clone();
        let blocker = input.blocked_by.clone();
        async move {
            call.authorize_task_write(&task_id).await?;
            call.authorize_task_write(&blocker).await
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                let outcome = remove_link_outcome(
                    &mut *ctx,
                    LinkType::Blocks,
                    &input.blocked_by,
                    &input.task_id,
                    &input.task_id,
                )
                .await?;
                let scope = ctx.read_scope();
                link_report(
                    &mut *ctx,
                    &scope,
                    &input.task_id,
                    TaskField::BlockedBy,
                    outcome,
                    Some(&input.task_id),
                )
                .await
            },
            |output| {
                (
                    link_effects(
                        &output.task.id,
                        TaskField::BlockedBy,
                        &output.changes,
                        &output.released,
                    ),
                    vec![Entity::Tasks],
                )
            },
        )
        .await
    }
}
