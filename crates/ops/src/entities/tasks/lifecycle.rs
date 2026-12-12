use super::*;

pub struct TasksClose;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CloseInput {
    #[schemars(description = "Full task id, e.g. 'LOG-82'.")]
    pub task_id: TaskKey,
    pub reason: ClosedReason,
}

impl Op for TasksClose {
    const NAME: &'static str = "tasks_close";
    const SUMMARY: &'static str = "Close a task by task_id with a reason: 'fixed' -> done, 'wontfix' | 'obsolete' | 'duplicate' | 'not-reproduced' -> cancelled.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;

    type Input = CloseInput;
    type Output = Closed;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async { close_task(&ctx.db, input.task_id.as_str(), input.reason).await },
            move |output| {
                let __entries = {
                    let mut entries = vec![crate::effects::task(
                        output.task.id.clone(),
                        crate::effects::strings(&["status", "closed_reason"]),
                        crate::effects::values(&output.changes),
                    )];
                    entries.extend(crate::effects::released(&output.released));
                    entries.extend(crate::effects::epics(output.closed_epic.as_ref(), None));
                    entries
                };
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

#[derive(Debug, Serialize, JsonSchema)]

pub struct TasksDelete;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteInput {
    pub task_id: TaskKey,
}

impl Op for TasksDelete {
    const NAME: &'static str = "tasks_delete";
    const SUMMARY: &'static str = "Soft-delete a task by task_id.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DeleteInput;
    type Output = Deleted;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async { xboct_log_core::delete_task(&ctx.db, input.task_id.as_str()).await },
            move |output| {
                let __entries = {
                    let mut entries = vec![crate::effects::task(
                        output.id.clone(),
                        crate::effects::strings(&["deleted_at"]),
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

pub struct TasksRestore;

impl Op for TasksRestore {
    const NAME: &'static str = "tasks_restore";
    const SUMMARY: &'static str = "Restore a soft-deleted task by task_id: clears deleted_at and the task is back on the board.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DeleteInput;
    type Output = Task;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async { xboct_log_core::restore_task(&ctx.db, input.task_id.as_str()).await },
            move |output| {
                let __entries = vec![crate::effects::task(
                    output.id.clone(),
                    crate::effects::strings(&["deleted_at"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

pub struct TasksMove;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveInput {
    pub task_id: TaskKey,
    #[schemars(description = "Destination project id (e.g. 'eit').")]
    pub project_id: ProjectId,
}

impl Op for TasksMove {
    const NAME: &'static str = "tasks_move";
    const SUMMARY: &'static str =
        "Move a task to another project: project_id is the destination project.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = MoveInput;
    type Output = Task;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                xboct_log_core::move_task(
                    &ctx.db,
                    input.task_id.as_str(),
                    input.project_id.as_str(),
                )
                .await
            },
            move |output| {
                let __entries = vec![crate::effects::task(
                    output.id.clone(),
                    crate::effects::strings(&["project_id"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}
