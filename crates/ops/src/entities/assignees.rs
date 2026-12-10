use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xboct_log_core::{
    AssigneeName, AssigneeRecord, OpName, Result, create_assignee, delete_assignee, list_assignees,
    rename_assignee,
};

use crate::{Ctx, EmptyInput, Items, Kind, Op};

pub struct AssigneesList;

impl Op for AssigneesList {
    const NAME: OpName = OpName::AssigneesList;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = EmptyInput;
    type Output = Items<AssigneeRecord>;

    async fn run(ctx: &Ctx, _input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let items = list_assignees(&ctx.db).await?;
            Ok(Items { items })
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: AssigneeName,
}

pub struct AssigneesCreate;

impl Op for AssigneesCreate {
    const NAME: OpName = OpName::AssigneesCreate;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = CreateInput;
    type Output = AssigneeRecord;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async { create_assignee(&ctx.db, &input.name).await }).await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenameInput {
    pub name: AssigneeName,
    pub new_name: AssigneeName,
}

pub struct AssigneesRename;

impl Op for AssigneesRename {
    const NAME: OpName = OpName::AssigneesRename;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = RenameInput;
    type Output = AssigneeRecord;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async { rename_assignee(&ctx.db, &input.name, &input.new_name).await }).await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteInput {
    pub name: AssigneeName,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DeleteOutput {
    pub name: AssigneeName,
}

pub struct AssigneesDelete;

impl Op for AssigneesDelete {
    const NAME: OpName = OpName::AssigneesDelete;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DeleteInput;
    type Output = DeleteOutput;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let removed = delete_assignee(&ctx.db, &input.name).await?;
            Ok(DeleteOutput { name: removed.name })
        })
        .await
    }
}
