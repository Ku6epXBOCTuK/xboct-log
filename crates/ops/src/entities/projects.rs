use crate::CommandOutcome;
use schemars::JsonSchema;
use xboct_log_core::OpsError;

use serde::{Deserialize, Serialize};
use xboct_log_core::{
    AppError, IdempotencyKey, NewProject, PatchField, Project, ProjectDetails, ProjectId,
    ProjectPatch, ProjectWithCounts, Result, create_project, get_project, list_projects,
    project_details, project_with_counts, require_repo, update_project,
};

use crate::{Ctx, Items, Kind, Op};

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct ListInput {
    pub include_archived: Option<bool>,
    #[schemars(
        description = "Case-insensitive substring match on the project name, slug, stable id, prefix or repo."
    )]
    pub q: Option<String>,
    #[schemars(
        description = "Exact repository lookup, canonical host/owner/name. Accepts a git URL and normalizes it."
    )]
    pub repo: Option<String>,
}

pub struct ProjectsList;

impl Op for ProjectsList {
    const NAME: &'static str = "projects_list";
    const SUMMARY: &'static str =
        "List projects; set includeArchived to also return archived ones.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = ListInput;
    type Output = Items<ProjectWithCounts>;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let repo = match input.repo {
                None => None,
                Some(raw) => Some(require_repo(&raw)?.to_lowercase()),
            };
            let query = input
                .q
                .map(|value| value.trim().to_lowercase())
                .filter(|value| !value.is_empty());

            let mut projects = Vec::new();
            let scope = ctx.read_scope();
            for project in
                list_projects(&mut *ctx, &scope, input.include_archived.unwrap_or(false)).await?
            {
                let matches_repo = match &repo {
                    None => true,
                    Some(repo) => {
                        project.repo.as_deref().unwrap_or_default().to_lowercase() == *repo
                    }
                };
                if !matches_repo {
                    continue;
                }
                let matches_query = match &query {
                    None => true,
                    Some(query) => {
                        project.id.as_str().to_lowercase().contains(query)
                            || project.slug.to_lowercase().contains(query)
                            || project.name.to_lowercase().contains(query)
                            || project.prefix.as_str().to_lowercase().contains(query)
                            || project
                                .repo
                                .as_deref()
                                .unwrap_or_default()
                                .to_lowercase()
                                .contains(query)
                    }
                };
                if !matches_query {
                    continue;
                }
                projects.push(project_with_counts(&mut *ctx, &scope, project).await?);
            }
            Ok(Items { items: projects })
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetInput {
    pub project_id: String,
}

pub struct ProjectsGet;

impl Op for ProjectsGet {
    const NAME: &'static str = "projects_get";
    const SUMMARY: &'static str = "Get a project by id with task and epic counts.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = GetInput;
    type Output = ProjectDetails;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let project_id = input.project_id.trim();
            if project_id.is_empty() {
                return Err(OpsError::ProjectIdEmpty.into());
            }
            let scope = ctx.read_scope();
            let project = get_project(&mut *ctx, &scope, project_id)
                .await?
                .ok_or_else(|| AppError::missing(&ProjectId::new(project_id)))?;
            project_details(&mut *ctx, &scope, project).await
        })
        .await
    }
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: String,
    pub prefix: String,
    #[schemars(
        description = "Git repository as host/owner/name; a full URL or SSH form is normalized. Optional."
    )]
    pub repo: Option<Option<String>>,
    #[schemars(
        description = xboct_log_core::IDEMPOTENT_DESCRIPTION
    )]
    #[serde(default)]
    pub force: bool,
}

impl From<CreateInput> for NewProject {
    fn from(input: CreateInput) -> Self {
        Self {
            name: input.name,
            prefix: input.prefix,
            repo: input.repo,
        }
    }
}

pub struct ProjectsCreate;

impl Op for ProjectsCreate {
    fn idempotency(
        ctx: &Ctx,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<Option<IdempotencyKey>>> + Send {
        let _ = ctx;
        crate::key_for_input::<Self, _>(ctx, input, input.force)
    }

    const NAME: &'static str = "projects_create";

    const SUMMARY: &'static str = "Create a project.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = CreateInput;
    type Output = Project;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async { create_project(&mut *ctx, input.into()).await },
            move |output| {
                let __entries = vec![crate::effects::project(
                    output.id.clone(),
                    crate::effects::strings(&["name", "repo"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Projects];
                (__entries, __entities)
            },
        )
        .await
    }
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PatchInput {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub archived: Option<bool>,
    #[serde(default)]
    #[schemars(
        description = "Git repository as host/owner/name; a full URL or SSH form is normalized. null clears it."
    )]
    pub repo: PatchField<String>,
}

impl From<PatchInput> for ProjectPatch {
    fn from(input: PatchInput) -> Self {
        Self {
            name: input.name,
            archived: input.archived,
            repo: input.repo,
        }
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub project_id: String,
    pub patch: PatchInput,
}

pub struct ProjectsUpdate;

impl Op for ProjectsUpdate {
    const NAME: &'static str = "projects_update";
    const SUMMARY: &'static str =
        "Rename a project, change its archived flag or set its repository.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = UpdateInput;
    type Output = Project;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async { update_project(&mut *ctx, input.project_id.trim(), input.patch.into()).await },
            move |output| {
                let __entries = vec![crate::effects::project(
                    output.id.clone(),
                    crate::effects::strings(&["name", "archived", "repo"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Projects];
                (__entries, __entities)
            },
        )
        .await
    }
}
