use schemars::JsonSchema;
use serde::Deserialize;
use xboct_log_core::{
    AppError, OpsError, ProjectId, Result, WebhookToken, WebhookTokenId, create_webhook_token,
    get_project, list_webhook_tokens, revoke_webhook_token, webhook_token_by_id,
};

use crate::{CommandOutcome, Items, Kind, Op};

fn project_id_input(project_id: &str) -> Result<&str> {
    let project_id = project_id.trim();
    if project_id.is_empty() {
        return Err(OpsError::ProjectIdEmpty.into());
    }
    Ok(project_id)
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    #[schemars(description = "Project id that owns the token.")]
    pub project_id: String,
    #[schemars(
        description = "Label of the token, unique among active tokens of the project. A revoked token frees its name."
    )]
    pub name: String,
}

pub struct WebhookTokensCreate;

impl Op for WebhookTokensCreate {
    const NAME: &'static str = "webhook_tokens_create";
    const SUMMARY: &'static str =
        "Create a project hook token. The token value is shown once and stored as a hash.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = CreateInput;
    type Output = xboct_log_core::IssuedWebhookToken;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let project_id = input.project_id.clone();
        async move {
            let project_id = project_id_input(&project_id)?;
            call.authorize_project_write(project_id)
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let project_id = project_id_input(&input.project_id)?;
            let scope = ctx.read_scope();
            let project = get_project(&mut *ctx, &scope, project_id)
                .await?
                .ok_or_else(|| AppError::missing(&ProjectId::new(project_id)))?;
            if project
                .repo
                .as_deref()
                .is_none_or(|repo| repo.trim().is_empty())
            {
                return Err(OpsError::ProjectRepositoryMissing {
                    id: project.id.to_string(),
                }
                .into());
            }
            create_webhook_token(&mut *ctx, project.id.as_str(), &input.name).await
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListInput {
    #[schemars(description = "Project id whose tokens are listed, including revoked ones.")]
    pub project_id: String,
}

pub struct WebhookTokensList;

impl Op for WebhookTokensList {
    const NAME: &'static str = "webhook_tokens_list";
    const SUMMARY: &'static str = "List hook tokens of a project, including revoked ones.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = ListInput;
    type Output = Items<WebhookToken>;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let project_id = project_id_input(&input.project_id)?;
            let scope = ctx.read_scope();
            let items = list_webhook_tokens(&mut *ctx, &scope, project_id).await?;
            Ok(Items { items })
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RevokeInput {
    #[schemars(description = "Token id from webhook_tokens_create or webhook_tokens_list.")]
    pub token_id: WebhookTokenId,
}

pub struct WebhookTokensRevoke;

impl Op for WebhookTokensRevoke {
    const NAME: &'static str = "webhook_tokens_revoke";
    const SUMMARY: &'static str =
        "Revoke a hook token. The token stops working and stays in the project history.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = RevokeInput;
    type Output = WebhookToken;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let token_id = input.token_id.clone();
        async move {
            let token = webhook_token_by_id(&mut *call, &token_id)
                .await?
                .ok_or_else(|| AppError::missing(&token_id))?;
            call.access
                .clone()
                .check_write(token.project_id.as_str(), || AppError::missing(&token_id))
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async { revoke_webhook_token(&mut *ctx, &input.token_id).await }).await
    }
}
