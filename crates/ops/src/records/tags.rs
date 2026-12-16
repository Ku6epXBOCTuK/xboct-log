use crate::CommandOutcome;
use schemars::JsonSchema;

use serde::{Deserialize, Serialize};
use xboct_log_core::{
    OneOrList, ProjectId, Result, Status, TagCount, TagInventoryEntry, TagName, TagQuery,
    TagRecord, ensure_tag, list_dictionary, list_tag_inventory, list_tags, rename_tag,
    set_tag_archived,
};

use crate::{EmptyInput, Kind, Op};

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ListInput {
    #[schemars(
        description = "Count only the tags of these projects. Accepts one id or a list of ids."
    )]
    pub project_id: Option<OneOrList<ProjectId>>,
    #[schemars(
        description = "Count only the tags of tasks in these statuses. Accepts one status or a list of statuses."
    )]
    pub status: Option<OneOrList<Status>>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TagListOutput {
    pub items: Vec<TagCount>,
    pub total: usize,
}

pub struct TagsList;

impl Op for TagsList {
    const NAME: &'static str = "tags_list";
    const SUMMARY: &'static str = "Read the tags in use: every tag with the number of tasks that carry it and the number of open ones.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = ListInput;
    type Output = TagListOutput;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let query = TagQuery {
                project_ids: input
                    .project_id
                    .map(OneOrList::into_vec)
                    .unwrap_or_default(),
                statuses: input.status.map(OneOrList::into_vec).unwrap_or_default(),
            };
            let scope = ctx.read_scope();
            let items = list_tags(&mut *ctx, &scope, &query).await?;
            Ok(TagListOutput {
                total: items.len(),
                items,
            })
        })
        .await
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DictionaryOutput {
    pub items: Vec<TagName>,
}

pub struct TagsDictionary;

impl Op for TagsDictionary {
    const NAME: &'static str = "tags_dictionary";
    const SUMMARY: &'static str =
        "List every tag name in the dictionary, including the tags that no task carries yet.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = EmptyInput;
    type Output = DictionaryOutput;

    async fn run(
        ctx: &mut crate::Call<'_>,
        _input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let items = list_dictionary(&mut *ctx, &scope)
                .await?
                .into_iter()
                .map(|tag| tag.tag)
                .collect();
            Ok(DictionaryOutput { items })
        })
        .await
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct InventoryOutput {
    pub items: Vec<TagInventoryEntry>,
    pub total: usize,
}

pub struct TagsInventory;

impl Op for TagsInventory {
    const NAME: &'static str = "tags_inventory";
    const SUMMARY: &'static str = "The whole tag dictionary including the archived tags and the tags no task carries, with usage counts.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = false;
    const LAZY: bool = true;

    type Input = EmptyInput;
    type Output = InventoryOutput;

    async fn run(
        ctx: &mut crate::Call<'_>,
        _input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let items = list_tag_inventory(&mut *ctx, &scope).await?;
            Ok(InventoryOutput {
                total: items.len(),
                items,
            })
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: String,
}

pub struct TagsCreate;

impl Op for TagsCreate {
    const NAME: &'static str = "tags_create";
    const SUMMARY: &'static str = "Add a tag to the dictionary.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Writer;

    type Input = CreateInput;
    type Output = TagRecord;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async { ensure_tag(&mut *ctx, &input.name).await },
            move |output| {
                let __entries = vec![crate::effects::tag(
                    &output.name,
                    crate::effects::strings(&["name"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Tags];
                (__entries, __entities)
            },
        )
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PatchInput {
    pub archived: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    pub name: String,
    pub patch: PatchInput,
}

pub struct TagsUpdate;

impl Op for TagsUpdate {
    const NAME: &'static str = "tags_update";
    const SUMMARY: &'static str = "Archive or restore a tag by name: pass archived in patch next to name (e.g. {name: 'design', patch: {archived: true}}).";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = UpdateInput;
    type Output = TagRecord;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let access = call.access.clone();
        let archived = input.patch.archived;
        async move {
            if archived {
                access.require_admin()
            } else {
                access.dictionary_write()
            }
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async { set_tag_archived(&mut *ctx, &input.name, input.patch.archived).await },
            move |output| {
                let __entries = vec![crate::effects::tag(
                    &output.name,
                    crate::effects::strings(&["archived"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Tags];
                (__entries, __entities)
            },
        )
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenameInput {
    pub name: String,
    pub new_name: String,
}

pub struct TagsRename;

impl Op for TagsRename {
    const NAME: &'static str = "tags_rename";
    const SUMMARY: &'static str =
        "Rename a tag everywhere: the dictionary entry and every task that carries it.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = RenameInput;
    type Output = TagRecord;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let from = input.name.as_str().to_string();
        crate::change_with(
            async { rename_tag(&mut *ctx, &input.name, &input.new_name).await },
            move |output| {
                let activity = vec![crate::effects::tag(
                    &output.name,
                    crate::effects::strings(&["name"]),
                    vec![serde_json::json!({
                        "field": "name",
                        "from": from,
                        "to": output.name.as_str()})],
                )];
                (activity, vec![xboct_log_core::Entity::Tags])
            },
        )
        .await
    }
}
