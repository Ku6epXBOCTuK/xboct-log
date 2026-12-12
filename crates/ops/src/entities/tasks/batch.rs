use std::path::Path;

use super::*;
use crate::CommandOutcome;
use crate::key_for_prepared;
use xboct_log_core::Tx;

async fn create_item(
    tx: &mut Tx,
    index: usize,
    task: NewTask,
    media_dir: &Path,
) -> Result<BatchOk, ItemError> {
    let created = create_task(&mut *tx, media_dir, task)
        .await
        .map_err(|error| ItemError { id: None, error })?;
    let changes = crate::effects::creation_changes(&created.task);
    Ok(created_ok(index, created, changes))
}

async fn update_task_item(
    tx: &mut Tx,
    index: usize,
    item: UpdateInput,
    _: &(),
) -> Result<BatchOk, ItemError> {
    let (task_id, command) = item.into_parts();
    let id = task_id.to_string();
    let outcome = xboct_log_core::update_task_detailed(&mut *tx, &task_id, command)
        .await
        .map_err(|error| ItemError {
            id: Some(id.clone()),
            error,
        })?;
    let warnings = warnings_for(&mut *tx, &outcome.task)
        .await
        .map_err(|error| ItemError {
            id: Some(id.clone()),
            error,
        })?;
    Ok(updated_ok(index, &id, outcome, warnings))
}

async fn close_task_item(
    tx: &mut Tx,
    index: usize,
    item: CloseInput,
    _: &(),
) -> Result<BatchOk, ItemError> {
    let id = item.task_id.to_string();
    let outcome = close_task_detailed(&mut *tx, &item.task_id, item.reason)
        .await
        .map_err(|error| ItemError {
            id: Some(id.clone()),
            error,
        })?;
    let warnings = warnings_for(&mut *tx, &outcome.task)
        .await
        .map_err(|error| ItemError {
            id: Some(id.clone()),
            error,
        })?;
    Ok(updated_ok(index, &id, outcome, warnings))
}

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
                run_items(
                    ctx,
                    input.items.len(),
                    input.items,
                    media_dir.as_path(),
                    create_item,
                )
                .await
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
            async { run_items(ctx, input.items.len(), input.items, &(), update_task_item).await },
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
            async { run_items(ctx, input.items.len(), input.items, &(), close_task_item).await },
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
