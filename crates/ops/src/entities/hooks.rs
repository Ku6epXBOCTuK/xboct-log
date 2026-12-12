use crate::CommandOutcome;
use schemars::JsonSchema;
use serde::Deserialize;
use xboct_log_core::{
    AppError, ClosedReason, Entity, Result, TaskKey, close_task_detailed, project_by_repo,
    require_repo, warnings_for,
};

use crate::entities::tasks::{BatchSummary, batch_error, summary, update_item, validate_items};
use crate::{Kind, Op};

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
        description = "Git repository of the project. A URL or SSH form is normalized to host/owner/name."
    )]
    pub remote: String,
    #[schemars(
        description = "Task numbers or full task ids. Bare numbers belong to the project selected by remote."
    )]
    pub tasks: Vec<TaskRef>,
    pub reason: ClosedReason,
}

impl Op for HookClose {
    const NAME: &'static str = "hook";
    const SUMMARY: &'static str = "Close tasks found by repository from a hook payload.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = false;
    const WEBHOOK: bool = true;

    type Input = HookCloseInput;
    type Output = BatchSummary;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                validate_items(input.tasks.len())?;
                let remote = require_repo(&input.remote)?;
                let project = project_by_repo(&mut *ctx, &remote).await?.ok_or_else(|| {
                    AppError::not_found(format!(
                        "no project with repository '{remote}'; set repo on the target project with projects_update"
                    ))
                })?;
                let prefix = project.prefix.as_str();
                let mut keys = Vec::with_capacity(input.tasks.len());
                for reference in input.tasks {
                    let key = match reference {
                        TaskRef::Number(number) => TaskKey::new(format!("{prefix}-{number}")),
                        TaskRef::Key(key) => {
                            let id = key.as_str();
                            let Some((key_prefix, _)) = id.rsplit_once('-') else {
                                return Err(AppError::validation(format!(
                                    "{id} is not a task id"
                                )));
                            };
                            if !key_prefix.eq_ignore_ascii_case(prefix) {
                                return Err(AppError::validation(format!(
                                    "task {id} does not belong to project {prefix}"
                                )));
                            }
                            key
                        }
                    };
                    keys.push(key);
                }

                let mut items = Vec::with_capacity(keys.len());
                for (index, key) in keys.into_iter().enumerate() {
                    let id = key.to_string();
                    ctx.tx()?.savepoint().await?;
                    match close_task_detailed(&mut *ctx, &key, input.reason).await {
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
                let entries = crate::effects::batch_entries(&output.items, |_| {
                    crate::effects::strings(&["status", "closed_reason"])
                });
                (entries, vec![Entity::Tasks])
            },
        )
        .await
    }
}
