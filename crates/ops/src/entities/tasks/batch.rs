use std::path::Path;

use super::*;
use crate::CommandOutcome;
use crate::key_for_prepared;
use xboct_log_core::{Access, AppError, Tx, project_of_task, resolve_task_id};

async fn check_task_write(
    tx: &mut Tx,
    access: &Access,
    key: &TaskKey,
    id: Option<String>,
) -> Result<(), ItemError> {
    let resolved = resolve_task_id(&mut *tx, key)
        .await
        .map_err(|error| ItemError {
            id: id.clone(),
            error,
        })?;
    let project = project_of_task(&mut *tx, &resolved)
        .await
        .map_err(|error| ItemError {
            id: id.clone(),
            error,
        })?
        .ok_or_else(|| ItemError {
            id: id.clone(),
            error: AppError::not_found(format!("task {key} not found")),
        })?;
    access
        .check_write(project.as_str(), || {
            AppError::not_found(format!("task {key} not found"))
        })
        .map_err(|error| ItemError { id, error })
}

async fn create_item(
    tx: &mut Tx,
    index: usize,
    task: NewTask,
    state: &(&Path, &Access),
) -> Result<BatchOk, ItemError> {
    let (media_dir, access) = *state;
    access
        .check_write(task.project_id.as_str(), || {
            AppError::not_found(format!("project {} not found", task.project_id))
        })
        .map_err(|error| ItemError { id: None, error })?;
    for link in &task.links {
        check_task_write(tx, access, &link.other_task_id, None).await?;
    }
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
    access: &Access,
) -> Result<BatchOk, ItemError> {
    let targets = item
        .links
        .iter()
        .map(|link| link.other_task_id.clone())
        .collect::<Vec<_>>();
    let (task_id, command) = item.into_parts();
    let id = task_id.to_string();
    check_task_write(tx, access, &task_id, Some(id.clone())).await?;
    for target in &targets {
        check_task_write(tx, access, target, Some(id.clone())).await?;
    }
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
    access: &Access,
) -> Result<BatchOk, ItemError> {
    let id = item.task_id.to_string();
    check_task_write(tx, access, &item.task_id, Some(id.clone())).await?;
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
        let access = ctx.access.clone();
        let state = (media_dir.as_path(), &access);
        crate::change_with(
            async { run_items(ctx, input.items.len(), input.items, &state, create_item).await },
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
        let access = ctx.access.clone();
        crate::change_with(
            async {
                run_items(
                    ctx,
                    input.items.len(),
                    input.items,
                    &access,
                    update_task_item,
                )
                .await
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
        let access = ctx.access.clone();
        crate::change_with(
            async {
                run_items(
                    ctx,
                    input.items.len(),
                    input.items,
                    &access,
                    close_task_item,
                )
                .await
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
