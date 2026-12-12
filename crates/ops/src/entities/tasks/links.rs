use super::*;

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
    #[schemars(
        description = xboct_log_core::TASK_ID_TARGET
    )]
    pub target: TaskKey,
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

fn linked_output(task: Task, changes: Vec<Change>, released: Vec<ReleasedLink>) -> Linked {
    Linked {
        task,
        changes,
        released,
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

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let field = match input.link_type {
            LinkKindInput::RelatesTo => TaskField::RelatesTo,
            LinkKindInput::Duplicates => TaskField::Duplicates,
        };
        crate::change(
            async {
                let (kind, field) = match input.link_type {
                    LinkKindInput::RelatesTo => {
                        (xboct_log_core::LinkType::RelatesTo, TaskField::RelatesTo)
                    }
                    LinkKindInput::Duplicates => {
                        (xboct_log_core::LinkType::Duplicates, TaskField::Duplicates)
                    }
                };
                let outcome = xboct_log_core::add_link_outcome(
                    &ctx.db,
                    kind,
                    input.task_id.as_str(),
                    input.target.as_str(),
                    input.task_id.as_str(),
                )
                .await?;
                let changes = outcome
                    .changes
                    .into_iter()
                    .filter(|change| change.field == field || change.field == TaskField::Status)
                    .collect();
                let task = get_task(&ctx.db, input.task_id.as_str()).await?;
                Ok(linked_output(task, changes, Vec::new()))
            },
            move |output| {
                let activity = vec![crate::effects::task(
                    output.task.id.clone(),
                    crate::effects::strings(&[field.as_str()]),
                    crate::effects::values(&output.changes),
                )];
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

pub struct TasksRemoveLink;

impl Op for TasksRemoveLink {
    const NAME: &'static str = "tasks_remove_link";
    const SUMMARY: &'static str = "Remove a relates_to or duplicates link between two tasks.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = LinkInput;
    type Output = Linked;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let field = match input.link_type {
            LinkKindInput::RelatesTo => TaskField::RelatesTo,
            LinkKindInput::Duplicates => TaskField::Duplicates,
        };
        crate::change(
            async {
                let (kind, field) = match input.link_type {
                    LinkKindInput::RelatesTo => {
                        (xboct_log_core::LinkType::RelatesTo, TaskField::RelatesTo)
                    }
                    LinkKindInput::Duplicates => {
                        (xboct_log_core::LinkType::Duplicates, TaskField::Duplicates)
                    }
                };
                let outcome = xboct_log_core::remove_link_outcome(
                    &ctx.db,
                    kind,
                    input.task_id.as_str(),
                    input.target.as_str(),
                    input.task_id.as_str(),
                )
                .await?;
                let changes = outcome
                    .changes
                    .into_iter()
                    .filter(|change| change.field == field || change.field == TaskField::Status)
                    .collect();
                let task = get_task(&ctx.db, input.task_id.as_str()).await?;
                Ok(linked_output(task, changes, Vec::new()))
            },
            move |output| {
                let activity = vec![crate::effects::task(
                    output.task.id.clone(),
                    crate::effects::strings(&[field.as_str()]),
                    crate::effects::values(&output.changes),
                )];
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

pub struct TasksAddBlocker;

impl Op for TasksAddBlocker {
    const NAME: &'static str = "tasks_add_blocker";
    const SUMMARY: &'static str = "Link two tasks: the task `task_id` becomes blocked by the task `blocked_by` (that is the blocker).";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = BlockerInput;
    type Output = Linked;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                let outcome = xboct_log_core::add_link_outcome(
                    &ctx.db,
                    xboct_log_core::LinkType::Blocks,
                    input.blocked_by.as_str(),
                    input.task_id.as_str(),
                    input.task_id.as_str(),
                )
                .await?;
                let changes = outcome
                    .changes
                    .into_iter()
                    .filter(|change| {
                        change.field == TaskField::BlockedBy || change.field == TaskField::Status
                    })
                    .collect();
                let released = outcome
                    .released
                    .into_iter()
                    .filter(|link| link.task_id != input.task_id)
                    .collect();
                let task = get_task(&ctx.db, input.task_id.as_str()).await?;
                Ok(linked_output(task, changes, released))
            },
            move |output| {
                let __entries = {
                    let mut entries = vec![crate::effects::task(
                        output.task.id.clone(),
                        crate::effects::strings(&["blocked_by"]),
                        crate::effects::values(&output.changes),
                    )];
                    entries.extend(crate::effects::released(&output.released));
                    entries
                };
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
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

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                let outcome = xboct_log_core::remove_link_outcome(
                    &ctx.db,
                    xboct_log_core::LinkType::Blocks,
                    input.blocked_by.as_str(),
                    input.task_id.as_str(),
                    input.task_id.as_str(),
                )
                .await?;
                let changes = outcome
                    .changes
                    .into_iter()
                    .filter(|change| {
                        change.field == TaskField::BlockedBy || change.field == TaskField::Status
                    })
                    .collect();
                let released = outcome
                    .released
                    .into_iter()
                    .filter(|link| link.task_id != input.task_id)
                    .collect();
                let task = get_task(&ctx.db, input.task_id.as_str()).await?;
                Ok(linked_output(task, changes, released))
            },
            move |output| {
                let __entries = {
                    let mut entries = vec![crate::effects::task(
                        output.task.id.clone(),
                        crate::effects::strings(&["blocked_by"]),
                        crate::effects::values(&output.changes),
                    )];
                    entries.extend(crate::effects::released(&output.released));
                    entries
                };
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}
