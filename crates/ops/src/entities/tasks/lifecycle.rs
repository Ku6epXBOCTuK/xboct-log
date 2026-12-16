use super::*;
use crate::CommandOutcome;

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
        crate::change(
            async { close_task(&mut *ctx, &input.task_id, input.reason).await },
            xboct_log_core::Entity::Tasks,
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
        crate::change(
            async { xboct_log_core::delete_task(&mut *ctx, &input.task_id).await },
            xboct_log_core::Entity::Tasks,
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

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let task_id = input.task_id.clone();
        async move { call.authorize_task_write_any(&task_id).await }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let task = xboct_log_core::restore_task(&mut *ctx, &input.task_id).await?;
        let effects = vec![crate::effects::task(
            task.id.clone(),
            crate::effects::strings(&["deleted_at"]),
            Vec::new(),
        )];
        Ok(CommandOutcome::task(task, effects))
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

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let task_id = input.task_id.clone();
        let project = input.project_id.clone();
        async move {
            call.authorize_task_write(&task_id).await?;
            call.authorize_project_write(project.as_str())
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let task =
            xboct_log_core::move_task(&mut *ctx, &input.task_id, input.project_id.as_str()).await?;
        let effects = vec![crate::effects::task(
            task.id.clone(),
            crate::effects::strings(&["project_id"]),
            Vec::new(),
        )];
        Ok(CommandOutcome::task(task, effects))
    }
}
