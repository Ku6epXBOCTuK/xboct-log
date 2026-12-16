use crate::CommandOutcome;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xboct_log_core::{
    AssigneeName, AssigneeRecord, Result, create_assignee, delete_assignee, list_assignees,
    rename_assignee,
};

use crate::{EmptyInput, Items, Kind, Op};

pub struct AssigneesList;

impl Op for AssigneesList {
    const NAME: &'static str = "assignees_list";
    const SUMMARY: &'static str =
        "List every assignee in the dictionary with the number of tasks assigned to each.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = EmptyInput;
    type Output = Items<AssigneeRecord>;

    async fn run(
        ctx: &mut crate::Call<'_>,
        _input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let items = list_assignees(&mut *ctx, &scope).await?;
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
    const NAME: &'static str = "assignees_create";
    const SUMMARY: &'static str = "Add a person to the assignees dictionary. Name matching is case-insensitive; the original case is kept.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = CreateInput;
    type Output = AssigneeRecord;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async { create_assignee(&mut *ctx, &input.name).await }).await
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
    const NAME: &'static str = "assignees_rename";
    const SUMMARY: &'static str =
        "Rename an assignee everywhere: assigned tasks follow the new name.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = RenameInput;
    type Output = AssigneeRecord;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async { rename_assignee(&mut *ctx, &input.name, &input.new_name).await }).await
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
    const NAME: &'static str = "assignees_delete";
    const SUMMARY: &'static str =
        "Delete an assignee from the dictionary; tasks that carry it become unassigned.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = DeleteInput;
    type Output = DeleteOutput;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let removed = delete_assignee(&mut *ctx, &input.name).await?;
            Ok(DeleteOutput { name: removed.name })
        })
        .await
    }
}
