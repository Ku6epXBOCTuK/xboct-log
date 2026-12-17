use super::*;
use crate::CommandOutcome;

pub struct TasksList;

impl Op for TasksList {
    const NAME: &'static str = "tasks_list";
    const SUMMARY: &'static str = "List tasks with filters, sorting and pagination.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = xboct_log_core::TaskFilters;
    type Output = TaskList;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            list_tasks(&mut *ctx, &scope, &input).await
        })
        .await
    }
}

pub struct TasksGet;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetInput {
    pub task_id: TaskKey,
}

impl Op for TasksGet {
    const NAME: &'static str = "tasks_get";
    const SUMMARY: &'static str = "Get a single task by task_id.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = GetInput;
    type Output = Task;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let mut task = get_task(&mut *ctx, &scope, input.task_id.as_str()).await?;
            if task.is_epic {
                let counts = count_epic_children_by_status(&mut *ctx, &task.id).await?;
                task.children_counts = Some(counts);
            }
            Ok(task)
        })
        .await
    }
}

pub struct TasksCreate;

impl Op for TasksCreate {
    fn idempotency(
        ctx: &Ctx,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<Option<IdempotencyKey>>> + Send {
        let _ = ctx;
        crate::key_for_input::<Self, _>(ctx, input, false)
    }

    const NAME: &'static str = "tasks_create";

    const SUMMARY: &'static str = "Create a task.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;

    type Input = NewTask;
    type Output = Created;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let project = input.project_id.clone();
        let targets: Vec<TaskKey> = input
            .links
            .iter()
            .map(|link| link.other_task_id.clone())
            .collect();
        async move {
            call.authorize_project_write(project.as_str())?;
            for key in &targets {
                call.authorize_task_write(key).await?;
            }
            Ok(())
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let media_dir = ctx.config.resolved_media_dir();
        crate::change(
            async { create_task(ctx.tx()?, &media_dir, input).await },
            xboct_log_core::Entity::Tasks,
        )
        .await
    }
}

pub struct TasksUpdate;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    #[schemars(description = "Full task id, e.g. 'LOG-82'.")]
    pub(crate) task_id: TaskKey,
    #[schemars(description = "Fields here override flat fields with the same name.")]
    #[serde(default)]
    patch: Option<TaskPatch>,
    #[serde(flatten)]
    flat: TaskPatch,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(description = "Add or remove task links in the same update.")]
    pub(crate) links: Vec<LinkMutation>,
}

impl UpdateInput {
    pub(crate) fn into_parts(self) -> (TaskKey, TaskUpdate) {
        let patch = match self.patch {
            Some(top) => <TaskPatch as xboct_log_core::Overlay>::overlay(self.flat, top),
            None => self.flat,
        };
        (
            self.task_id,
            TaskUpdate {
                patch,
                links: self.links,
            },
        )
    }
}

impl Op for TasksUpdate {
    const NAME: &'static str = "tasks_update";
    const SUMMARY: &'static str = "Update fields of an existing task by task_id.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;

    type Input = UpdateInput;
    type Output = Updated;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let task_id = input.task_id.clone();
        let targets: Vec<TaskKey> = input
            .links
            .iter()
            .map(|link| link.other_task_id.clone())
            .collect();
        async move {
            call.authorize_task_write(&task_id).await?;
            for key in &targets {
                call.authorize_task_write(key).await?;
            }
            Ok(())
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let (task_id, command) = input.into_parts();
        crate::change(
            async { update_task(&mut *ctx, &task_id, command).await },
            xboct_log_core::Entity::Tasks,
        )
        .await
    }
}
