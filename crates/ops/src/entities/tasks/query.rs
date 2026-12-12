use super::*;
use crate::framework::update_input;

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
        let media_dir = ctx.config.resolved_media_dir();
        crate::change(
            async { create_task(&ctx.db, &media_dir, input).await },
            move |output| {
                let mut __entries = vec![crate::effects::task(
                    output.task.id.clone(),
                    crate::effects::creation_fields(&output.task),
                    crate::effects::values(&crate::effects::creation_changes(&output.task)),
                )];
                if !output.links.is_empty() {
                    let fields = output
                        .links
                        .iter()
                        .map(|link| link.field.as_str().to_string())
                        .collect::<Vec<_>>();
                    let values = output
                        .links
                        .iter()
                        .map(|link| {
                            json!({
                                "field": link.field.as_str(),
                                "from": serde_json::Value::Null,
                                "to": link.target.as_str(),
                            })
                        })
                        .collect::<Vec<_>>();
                    __entries.push(crate::effects::task(output.task.id.clone(), fields, values));
                }
                for item in &output.attachments {
                    __entries.push(crate::effects::attachment(
                        &output.task.id,
                        &item.file_name,
                        item.id.as_str(),
                        true,
                    ));
                }
                __entries.extend(crate::effects::released(&output.released));
                let __entities = vec![xboct_log_core::Entity::Tasks];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

pub struct TasksUpdate;

update_input! {
    pub struct UpdateInput {
        #[schemars(description = "Full task id, e.g. 'LOG-82'.")]
        task_id: TaskKey;
        TaskPatch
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
