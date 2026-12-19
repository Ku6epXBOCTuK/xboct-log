use crate::CommandOutcome;
use schemars::JsonSchema;
use xboct_log_core::OpsError;

use serde::Deserialize;
use xboct_log_core::{
    ActivityPage, ActivitySearch, HistoryPage, Result, TaskKey, list_activity,
    resolve_task_id_scoped, search_activity, validate_activity_search,
};

use crate::{Kind, Op};

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HistoryInput {
    pub task_id: TaskKey,
    #[serde(default)]
    pub limit: Option<i64>,
}

pub struct TasksHistory;

impl Op for TasksHistory {
    const NAME: &'static str = "tasks_history";
    const SUMMARY: &'static str =
        "Show the change log of one task: time, source, client and touched fields.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = HistoryInput;
    type Output = HistoryPage;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let key = resolve_task_id_scoped(&mut *ctx, &scope, &input.task_id).await?;
            list_activity(&mut *ctx, "task", key.as_str(), input.limit, None).await
        })
        .await
    }
}

pub struct ActivitiesList;

impl Op for ActivitiesList {
    const NAME: &'static str = "activity_list";
    const SUMMARY: &'static str =
        "Read the interaction log of the whole backlog with filters and pagination.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = ActivitySearch;
    type Output = ActivityPage;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        if let Some(name) = &input.op
            && !crate::registry::has_operation(name)
        {
            return Err(OpsError::UnknownActivityOperation {
                name: name.to_string(),
            }
            .into());
        }
        crate::plain(async {
            validate_activity_search(&input)?;
            let mut page = search_activity(&mut *ctx, &input).await?;
            page.ops.retain(|name| crate::registry::has_operation(name));
            Ok(page)
        })
        .await
    }
}
