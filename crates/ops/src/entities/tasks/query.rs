use super::*;

pub struct TasksList;

impl Op for TasksList {
    const NAME: &'static str = "tasks_list";
    const SUMMARY: &'static str = "List tasks with filters, sorting and pagination.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = xboct_log_core::TaskFilters;
    type Output = TaskList;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async { list_tasks(&ctx.db, &input).await }).await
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

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let mut task = get_task(&ctx.db, input.task_id.as_str()).await?;
            if task.is_epic {
                let counts = count_epic_children_by_status(&ctx.db, task.id.as_str()).await?;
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
        crate::key_for_input::<Self, _>(input, false)
    }

    const NAME: &'static str = "tasks_create";

    const SUMMARY: &'static str = "Create a task.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;

    type Input = NewTask;
    type Output = Created;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(async { create_task(&ctx.db, input).await }, move |output| {
            let __entries = vec![crate::effects::task(
                output.task.id.clone(),
                crate::effects::creation_fields(&output.task),
                crate::effects::values(&crate::effects::creation_changes(&output.task)),
            )];
            let __entities = vec![xboct_log_core::Entity::Tasks];
            Ok(crate::Change::changed(output, __entries, __entities))
        })
        .await
    }
}

pub struct TasksUpdate;

// NOTE: serde ignores deny_unknown_fields on a flattened field, so the outer
// struct must deny unknown keys to reject typos in flat patch fields.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    #[schemars(description = "Full task id, e.g. 'LOG-82'.")]
    pub task_id: TaskKey,
    #[schemars(description = "Fields here override flat fields with the same name.")]
    #[serde(default)]
    pub patch: Option<TaskPatch>,
    #[serde(flatten)]
    pub flat: TaskPatch,
}

impl UpdateInput {
    pub(crate) fn into_parts(self) -> (TaskKey, TaskPatch) {
        let Self {
            task_id,
            patch,
            flat,
        } = self;
        (task_id, crate::merge_patch(flat, patch))
    }
}

impl Op for TasksUpdate {
    const NAME: &'static str = "tasks_update";
    const SUMMARY: &'static str = "Update fields of an existing task by task_id.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;

    type Input = UpdateInput;
    type Output = Updated;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let (task_id, patch) = input.into_parts();
        crate::change(
            async { update_task(&ctx.db, task_id.as_str(), patch).await },
            move |output| {
                let __entries = {
                    let mut entries = vec![crate::effects::task(
                        output.task.id.clone(),
                        crate::effects::change_fields(&output.changes),
                        crate::effects::values(&output.changes),
                    )];
                    entries.extend(crate::effects::released(&output.released));
                    entries.extend(crate::effects::epics(
                        output.closed_epic.as_ref(),
                        output.reopened_epic.as_ref(),
                    ));
                    entries
                };
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}
