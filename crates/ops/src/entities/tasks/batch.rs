use super::*;
use crate::CommandOutcome;
use crate::key_for_prepared;

pub struct TasksCreateMany;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateManyInput {
    #[schemars(
        description = "At least one item; every item needs its own project_id and title, and epic_id is optional. A top-level project_id is not accepted. Example: {\"items\":[{\"project_id\":\"brul\",\"title\":\"...\",\"epic_id\":\"BRUL-276\"}]}"
    )]
    pub items: Vec<NewTask>,
    #[schemars(
        description = xboct_log_core::IDEMPOTENT_TASK_DESCRIPTION
    )]
    #[serde(default)]
    pub force: bool,
}

impl Op for TasksCreateMany {
    const NAME: &'static str = "tasks_create_many";
    const SUMMARY: &'static str = "Create several tasks in one call.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = CreateManyInput;
    type Output = BatchSummary;

    fn idempotency_in(
        ctx: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl Future<Output = Result<Option<IdempotencyKey>>> + Send {
        key_for_prepared::<Self>(&mut *ctx, &input.items, input.force)
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let media_dir = ctx.config.resolved_media_dir();
        crate::change_with(
            async {
                validate_items(input.items.len())?;
                let mut items = Vec::with_capacity(input.items.len());
                for (index, task) in input.items.into_iter().enumerate() {
                    ctx.tx()?.savepoint().await?;
                    match create_task(&mut *ctx, &media_dir, task).await {
                        Ok(created) => {
                            ctx.tx()?.release_savepoint().await?;
                            let changes = crate::effects::creation_changes(&created.task);
                            items.push(BatchItem::Ok(Box::new(BatchOk {
                                index,
                                id: Some(created.task.id.to_string()),
                                ok: true,
                                task: created.task,
                                changes,
                                released: created.released,
                                warnings: created.warnings,
                                attachments: created.attachments,
                                closed_epic: None,
                                reopened_epic: None,
                            })))
                        }
                        Err(error) => {
                            ctx.tx()?.rollback_savepoint().await?;
                            items.push(batch_error(index, None, &error));
                        }
                    }
                }
                Ok(summary(items))
            },
            move |output| {
                let __entries = crate::effects::batch_entries(&output.items, |item| {
                    crate::effects::creation_fields(&item.task)
                });
                let __entities = vec![xboct_log_core::Entity::Tasks];
                (__entries, __entities)
            },
        )
        .await
    }
}

pub struct TasksUpdateMany;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UpdateManyInput {
    pub items: Vec<UpdateInput>,
}

impl Op for TasksUpdateMany {
    const NAME: &'static str = "tasks_update_many";
    const SUMMARY: &'static str = "Update several tasks in one call.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = UpdateManyInput;
    type Output = BatchSummary;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                validate_items(input.items.len())?;
                let mut items = Vec::with_capacity(input.items.len());
                for (index, item) in input.items.into_iter().enumerate() {
                    let (task_id, command) = item.into_parts();
                    let id = task_id.to_string();
                    ctx.tx()?.savepoint().await?;
                    let result =
                        xboct_log_core::update_task_detailed(&mut *ctx, &task_id, command).await;
                    match result {
                        Ok(outcome) => {
                            ctx.tx()?.release_savepoint().await?;
                            let warnings = warnings_for(&mut *ctx, &outcome.task).await?;
                            items.push(update_item(index, &id, outcome, warnings));
                        }
                        Err(error) => {
                            ctx.tx()?.rollback_savepoint().await?;
                            items.push(batch_error(index, Some(&id), &error));
                        }
                    }
                }
                Ok(summary(items))
            },
            move |output| {
                let __entries = crate::effects::batch_entries(&output.items, |item| {
                    crate::effects::change_fields(&item.changes)
                });
                let __entities = vec![xboct_log_core::Entity::Tasks];
                (__entries, __entities)
            },
        )
        .await
    }
}

pub struct TasksCloseMany;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CloseManyInput {
    pub items: Vec<CloseInput>,
}

impl Op for TasksCloseMany {
    const NAME: &'static str = "tasks_close_many";
    const SUMMARY: &'static str = "Close several tasks in one call.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = CloseManyInput;
    type Output = BatchSummary;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                validate_items(input.items.len())?;
                let mut items = Vec::with_capacity(input.items.len());
                for (index, item) in input.items.into_iter().enumerate() {
                    let id = item.task_id.to_string();
                    ctx.tx()?.savepoint().await?;
                    match close_task_detailed(&mut *ctx, &item.task_id, item.reason).await {
                        Ok(outcome) => {
                            ctx.tx()?.release_savepoint().await?;
                            let warnings = warnings_for(&mut *ctx, &outcome.task).await?;
                            items.push(update_item(index, &id, outcome, warnings));
                        }
                        Err(error) => {
                            ctx.tx()?.rollback_savepoint().await?;
                            items.push(batch_error(index, Some(&id), &error));
                        }
                    }
                }
                Ok(summary(items))
            },
            move |output| {
                let __entries = crate::effects::batch_entries(&output.items, |_| {
                    crate::effects::strings(&["status", "closed_reason"])
                });
                let __entities = vec![xboct_log_core::Entity::Tasks];
                (__entries, __entities)
            },
        )
        .await
    }
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LinkKindInput {
    RelatesTo,
    Duplicates,
}
