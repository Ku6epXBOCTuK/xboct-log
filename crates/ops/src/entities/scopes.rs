use crate::CommandOutcome;
use schemars::JsonSchema;

use serde::{Deserialize, Serialize};
use xboct_log_core::{
    AppError, IdempotencyKey, ProjectId, Result, Scope, ScopeDeleteReport, ScopeId,
    ScopeWithCounts, count_tasks_by_scope, create_scope, delete_scope_detailed, get_scope,
    list_scopes, preview_scope_delete, scoped_project_ids, update_scope,
};

use crate::{Ctx, EmptyInput, Items, Kind, Op};

fn required_project(value: &str) -> Result<ProjectId> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation("project_id must not be empty"));
    }
    Ok(ProjectId::new(trimmed))
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ListInput {
    pub project_id: Option<String>,
}

pub struct ScopesList;

impl Op for ScopesList {
    const NAME: &'static str = "scopes_list";
    const SUMMARY: &'static str = "List scopes with their task and epic counts.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = ListInput;
    type Output = Items<ScopeWithCounts>;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let project = input
                .project_id
                .as_deref()
                .map(required_project)
                .transpose()?;
            let scope = ctx.read_scope();
            let counts = count_tasks_by_scope(&mut *ctx, &scope, project.as_ref()).await?;
            let scopes = list_scopes(&mut *ctx, &scope, project.as_ref()).await?;
            Ok(Items {
                items: scopes
                    .into_iter()
                    .map(|scope| {
                        let count = counts.get(&scope.id.get()).copied().unwrap_or_default();
                        ScopeWithCounts::new(scope, count)
                    })
                    .collect(),
            })
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetInput {
    pub scope_id: ScopeId,
}

pub struct ScopesGet;

impl Op for ScopesGet {
    const NAME: &'static str = "scopes_get";
    const SUMMARY: &'static str = "Get a scope by id with its task and epic counts.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = GetInput;
    type Output = ScopeWithCounts;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let found = get_scope(&mut *ctx, &scope, input.scope_id)
                .await?
                .ok_or_else(|| {
                    AppError::not_found(format!("scope {} not found", input.scope_id))
                })?;
            let counts = count_tasks_by_scope(&mut *ctx, &scope, None).await?;
            let count = counts.get(&found.id.get()).copied().unwrap_or_default();
            Ok(ScopeWithCounts::new(found, count))
        })
        .await
    }
}

pub struct ScopesProjectIds;

impl Op for ScopesProjectIds {
    const NAME: &'static str = "scopes_project_ids";
    const SUMMARY: &'static str = "List ids of all projects that have at least one scope.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = EmptyInput;
    type Output = Items<ProjectId>;

    async fn run(
        ctx: &mut crate::Call<'_>,
        _input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let items = scoped_project_ids(&mut *ctx, &scope).await?;
            Ok(Items { items })
        })
        .await
    }
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub project_id: String,
    pub name: String,
    #[schemars(
        description = xboct_log_core::IDEMPOTENT_DESCRIPTION
    )]
    #[serde(default)]
    pub force: bool,
}

pub struct ScopesCreate;

impl Op for ScopesCreate {
    fn idempotency(
        ctx: &Ctx,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<Option<IdempotencyKey>>> + Send {
        let _ = ctx;
        crate::key_for_input::<Self, _>(ctx, input, input.force)
    }

    const NAME: &'static str = "scopes_create";

    const SUMMARY: &'static str = "Create a scope in a project.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = CreateInput;
    type Output = Scope;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let project = input.project_id.trim().to_owned();
        async move {
            if project.is_empty() {
                return Err(AppError::validation("project_id must not be empty"));
            }
            call.authorize_project_write(&project)
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                let project = required_project(&input.project_id)?;
                create_scope(&mut *ctx, &project, &input.name).await
            },
            move |output| {
                let __entries = vec![crate::effects::scope(
                    output.id,
                    crate::effects::strings(&["project_id", "name"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Scopes];
                (__entries, __entities)
            },
        )
        .await
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PatchInput {
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub scope_id: ScopeId,
    pub patch: PatchInput,
}

pub struct ScopesUpdate;

impl Op for ScopesUpdate {
    const NAME: &'static str = "scopes_update";
    const SUMMARY: &'static str = "Rename a scope by scope_id: pass the new name in patch next to scope_id (e.g. {scope_id: 3, patch: {name: 'Design'}}).";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = UpdateInput;
    type Output = Scope;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let scope_id = input.scope_id;
        async move { call.authorize_scope_write(scope_id).await }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let fields = if input.patch.name.is_some() {
            crate::effects::strings(&["name"])
        } else {
            Vec::new()
        };
        crate::change_with(
            async { update_scope(&mut *ctx, input.scope_id, input.patch.name.as_deref()).await },
            move |output| {
                let activity = vec![crate::effects::scope(output.id, fields, Vec::new())];
                (activity, vec![xboct_log_core::Entity::Scopes])
            },
        )
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteInput {
    pub scope_id: ScopeId,
    #[schemars(
        description = "Preview the deletion instead of performing it: returns the scope and the ids of the tasks and epics that would lose the scope."
    )]
    pub dry_run: Option<bool>,
}

pub struct ScopesDelete;

impl Op for ScopesDelete {
    const NAME: &'static str = "scopes_delete";
    const SUMMARY: &'static str =
        "Delete a scope by scope_id; its tasks lose the scope assignment.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DeleteInput;
    type Output = ScopeDeleteReport;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let scope_id = input.scope_id;
        async move { call.authorize_scope_write(scope_id).await }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let dry_run = input.dry_run.unwrap_or(false);
        crate::change_with(
            async {
                if input.dry_run.unwrap_or(false) {
                    return preview_scope_delete(&mut *ctx, input.scope_id).await;
                }
                delete_scope_detailed(&mut *ctx, input.scope_id).await
            },
            move |output| {
                if dry_run {
                    return (Vec::new(), Vec::new());
                }
                let mut activity = vec![crate::effects::scope(
                    output.scope.id,
                    Vec::new(),
                    Vec::new(),
                )];
                for tasks in [&output.task_ids, &output.epic_ids] {
                    for task in tasks {
                        activity.push(crate::effects::task(
                            task.clone(),
                            crate::effects::strings(&["scope_id"]),
                            vec![serde_json::json!({
                                "field": "scope_id",
                                "from": output.scope.id.get(),
                                "to": null})],
                        ));
                    }
                }
                (activity, vec![xboct_log_core::Entity::Scopes])
            },
        )
        .await
    }
}
