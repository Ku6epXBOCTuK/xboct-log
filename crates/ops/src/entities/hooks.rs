use schemars::JsonSchema;
use serde::Deserialize;
use xboct_log_core::{
    AccessError, AppError, AuthError, ClosedReason, Entity, OpsError, Result, Sql, TaskKey, Tx,
    close_task_detailed, project_by_id, require_repo, warnings_for,
};

use crate::CommandOutcome;
use crate::batch::{BatchOk, BatchSummary, ItemError, run_items, updated_ok, validate_items};
use crate::{Kind, Op};

async fn hook_close_item(
    tx: &mut Tx,
    index: usize,
    key: TaskKey,
    reason: &ClosedReason,
) -> Result<BatchOk, ItemError> {
    let id = key.to_string();
    let outcome = close_task_detailed(&mut *tx, &key, *reason)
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

pub struct HookClose;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum TaskRef {
    Number(u64),
    Key(TaskKey),
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HookCloseInput {
    #[schemars(
        description = "Git repository of the project. A URL or SSH form is normalized to host/owner/name and compared with the repository of the project selected by the hook token."
    )]
    pub remote: String,
    #[schemars(
        description = "Task numbers or full task ids. Bare numbers belong to the project selected by the hook token."
    )]
    pub tasks: Vec<TaskRef>,
    pub reason: ClosedReason,
}

impl Op for HookClose {
    const NAME: &'static str = "hook";
    const SUMMARY: &'static str = "Close tasks in the project selected by the hook token.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = false;
    const WEBHOOK: bool = true;

    type Input = HookCloseInput;
    type Output = BatchSummary;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let remote = input.remote.clone();
        let project_id = call
            .access
            .webhook_project()
            .map(|(project_id, _)| project_id.clone());
        async move {
            let Some(project_id) = project_id else {
                return Err(AuthError::HookTokenRequired.into());
            };
            let remote = require_repo(&remote)?;
            let mut conn = call.conn().await?;
            let project = project_by_id(&mut conn, project_id.as_str())
                .await?
                .ok_or_else(|| AppError::missing(&project_id))?;
            let matches = project
                .repo
                .as_deref()
                .is_some_and(|repo| repo.eq_ignore_ascii_case(&remote));
            if !matches {
                return Err(AccessError::WebhookRepositoryMismatch.into());
            }
            Ok(())
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                validate_items(input.tasks.len())?;
                let Some((project_id, _)) = ctx.access.webhook_project() else {
                    return Err(AuthError::HookTokenRequired.into());
                };
                let project_id = project_id.clone();
                let project = {
                    let mut conn = ctx.conn().await?;
                    project_by_id(&mut conn, project_id.as_str())
                        .await?
                        .ok_or_else(|| AppError::missing(&project_id))?
                };
                let prefix = project.prefix.as_str();
                let mut keys = Vec::with_capacity(input.tasks.len());
                for reference in input.tasks {
                    let key = match reference {
                        TaskRef::Number(number) => TaskKey::new(format!("{prefix}-{number}")),
                        TaskRef::Key(key) => {
                            let id = key.as_str();
                            let Some((key_prefix, _)) = id.rsplit_once('-') else {
                                return Err(OpsError::NotTaskId { id: id.to_string() }.into());
                            };
                            if !key_prefix.eq_ignore_ascii_case(prefix) {
                                return Err(OpsError::TaskProjectMismatch {
                                    id: id.to_string(),
                                    prefix: prefix.to_string(),
                                }
                                .into());
                            }
                            key
                        }
                    };
                    keys.push(key);
                }

                run_items(ctx, keys.len(), keys, &input.reason, hook_close_item).await
            },
            move |output| {
                let entries = crate::effects::batch_entries(&output.items, |_| {
                    crate::effects::strings(&["status", "closed_reason"])
                });
                (entries, vec![Entity::Tasks])
            },
        )
        .await
    }
}
