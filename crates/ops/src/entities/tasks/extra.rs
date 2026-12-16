use super::*;
use crate::CommandOutcome;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OptionsInput {
    #[schemars(description = "Project id: the tasks of this project only.")]
    #[serde(default)]
    project_id: Option<ProjectId>,
    #[schemars(
        description = "Search over the whole backlog: words are OR-ed, =12 and =LOG-12 match one task exactly."
    )]
    #[serde(default)]
    q: Option<String>,
    #[schemars(description = "Item cap, 50 by default.")]
    #[serde(default)]
    limit: Option<i64>,
}

pub struct TasksOptions;

impl Op for TasksOptions {
    const NAME: &'static str = "tasks_options";
    const SUMMARY: &'static str = "List tasks as a compact picker source: used to fill the epic, blocker and related-task lists of the forms.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = OptionsInput;
    type Output = TaskList;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            validate_limit(input.limit, 50, 5000)?;
            let scope = ctx.read_scope();
            xboct_log_core::task_options(
                &mut *ctx,
                &scope,
                input.project_id.as_ref().map(ProjectId::as_str),
                input.q.as_deref(),
                input.limit,
            )
            .await
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StatsInput {}

pub struct TasksStats;

impl Op for TasksStats {
    const NAME: &'static str = "tasks_stats";
    const SUMMARY: &'static str = "Read aggregate task counts per status and per epic.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = StatsInput;
    type Output = TaskStats;

    async fn run(
        ctx: &mut crate::Call<'_>,
        _input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            xboct_log_core::task_stats(&mut *ctx, &scope).await
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RevisionsInput {
    task_id: TaskKey,
    #[schemars(
        description = "Keep only the revisions of this field. Omit it to get both descriptions and comments."
    )]
    #[serde(default)]
    field: Option<String>,
    #[schemars(description = "Maximum number of revisions to return (default 50, max 200).")]
    #[serde(default)]
    limit: Option<i64>,
}

pub struct TasksRevisionsList;

impl Op for TasksRevisionsList {
    const NAME: &'static str = "tasks_revisions_list";
    const SUMMARY: &'static str = "Read the previous texts of one task: the description and the comment bodies that were replaced by an edit.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = RevisionsInput;
    type Output = RevisionsPage;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            if let Some(field) = &input.field
                && field != "description"
                && field != "comment"
            {
                return Err(AppError::validation(
                    "field must be 'description' or 'comment'",
                ));
            }
            validate_limit(input.limit, 50, 200)?;
            let scope = ctx.read_scope();
            xboct_log_core::list_revisions(
                &mut *ctx,
                &scope,
                &input.task_id,
                input.field.as_deref(),
                input.limit,
            )
            .await
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeletedListInput {
    #[schemars(description = "Project id: keeps only the deleted tasks of that project.")]
    #[serde(default)]
    project_id: Option<ProjectId>,
    #[schemars(description = "Text to search in the id, the title and the description.")]
    #[serde(default)]
    q: Option<String>,
    #[schemars(description = "Maximum number of tasks to return (default 50, max 200).")]
    #[serde(default)]
    limit: Option<i64>,
    #[schemars(description = "Number of tasks to skip, for pagination.")]
    #[serde(default)]
    offset: Option<i64>,
    #[schemars(description = "Fields to include in each deleted task, as an array of names.")]
    #[serde(default)]
    fields: Option<FieldSelection>,
}

pub struct TasksDeletedList;

impl Op for TasksDeletedList {
    const NAME: &'static str = "tasks_deleted_list";
    const SUMMARY: &'static str = "List the soft-deleted tasks of the backlog: the ones that were deleted and are still recoverable.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = DeletedListInput;
    type Output = TaskList;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let limit = validate_limit(input.limit, 50, 200)?.get();
            let offset = validate_offset(input.offset)?.get();
            let mut query = json!({
                "deleted_only": true,
                "limit": limit,
                "offset": offset
            });
            if let Some(fields) = input.fields {
                query["fields"] = match fields {
                    FieldSelection::Csv(value) => json!(value),
                    FieldSelection::List(values) => json!(values),
                };
            }
            if let Some(project_id) = &input.project_id {
                query["project_id"] = json!(project_id);
            }
            if let Some(q) = &input.q {
                query["q"] = json!(q);
            }
            let filters: xboct_log_core::TaskFilters = serde_json::from_value(query)?;
            let scope = ctx.read_scope();
            list_tasks(&mut *ctx, &scope, &filters).await
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetManyInput {
    #[schemars(description = "List of task IDs to fetch.")]
    task_ids: Vec<TaskKey>,
}

pub struct TasksGetMany;

impl Op for TasksGetMany {
    const NAME: &'static str = "tasks_get_many";
    const SUMMARY: &'static str = "Get multiple tasks by their IDs in a single call.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    type Input = GetManyInput;
    type Output = TaskMany;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let ids: Vec<String> = input
                .task_ids
                .iter()
                .map(|key| key.as_str().to_string())
                .collect();
            let scope = ctx.read_scope();
            let many = xboct_log_core::get_tasks_by_ids(&mut *ctx, &scope, &ids).await?;
            Ok(many)
        })
        .await
    }
}
