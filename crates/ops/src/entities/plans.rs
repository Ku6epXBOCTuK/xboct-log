use crate::CommandOutcome;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xboct_log_core::{
    IdempotencyKey, Plan, PlanIdRef, PlanItem, PlanNote, PlanNoteId, PlanPatch, PlanStatus,
    PlanWithCounts, Result, TaskKey, TaskList, TextRevision, add_plan_items, add_plan_note,
    create_plan, delete_plan, delete_plan_note, edit_plan_note, list_deleted_plan_notes,
    list_plan_note_revisions, list_plan_notes, plan_counts, query_plan_items, query_plans,
    remove_plan_item, reorder_plan_items, require_plan, resolve_plan_id, restore_plan,
    restore_plan_note, update_plan,
};

use crate::framework::update_input;
use crate::{Ctx, Items, Kind, Op};

pub struct PlansList;

impl Op for PlansList {
    const NAME: &'static str = "plans_list";
    const SUMMARY: &'static str = "List all plans across every project: a plan has no project_id and its items may come from any project.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = xboct_log_core::PlanQuery;
    type Output = Items<PlanWithCounts>;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            Ok(Items {
                items: query_plans(&mut *ctx, &scope, &input).await?,
            })
        })
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanIdInput {
    #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
    pub plan_id: PlanIdRef,
}

pub struct PlansGet;

impl Op for PlansGet {
    const NAME: &'static str = "plans_get";
    const SUMMARY: &'static str = "Get one plan by plan_id (short key 'PL-1' or UUID) with tasks_count and closed_tasks_count.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = PlanIdInput;
    type Output = PlanWithCounts;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let plan_id = resolve_plan_id(&mut *ctx, &input.plan_id).await?;
            let plan = require_plan(&mut *ctx, &scope, &plan_id).await?;
            let counts = plan_counts(&mut *ctx, &scope, &plan.id).await?;
            Ok(PlanWithCounts::new(plan, counts))
        })
        .await
    }
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateInput {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<PlanStatus>,
    #[schemars(
        description = xboct_log_core::IDEMPOTENT_DESCRIPTION
    )]
    #[serde(default)]
    pub force: bool,
}

pub struct PlansCreate;

impl Op for PlansCreate {
    fn idempotency(
        ctx: &Ctx,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<Option<IdempotencyKey>>> + Send {
        let _ = ctx;
        crate::key_for_input::<Self, _>(ctx, input, input.force)
    }

    const NAME: &'static str = "plans_create";

    const SUMMARY: &'static str = "Create a global plan.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = CreateInput;
    type Output = Plan;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let mut fields = crate::effects::strings(&["name"]);
        if input.description.is_some() {
            fields.push("description".to_string());
        }
        if input.status.is_some() {
            fields.push("status".to_string());
        }
        crate::change_with(
            async {
                create_plan(
                    &mut *ctx,
                    &input.name,
                    input.description.as_deref().unwrap_or(""),
                    input.status.unwrap_or(PlanStatus::Backlog),
                )
                .await
            },
            move |output| {
                let activity = vec![crate::effects::plan(
                    &PlanIdRef::from(output.id.clone()),
                    fields,
                    Vec::new(),
                )];
                (activity, vec![xboct_log_core::Entity::Plans])
            },
        )
        .await
    }
}

update_input! {
    pub struct UpdateInput {
        #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
        plan_id: PlanIdRef;
        PlanPatch, expected_updated_at: Option<String>
    }
}

pub struct PlansUpdate;

impl Op for PlansUpdate {
    const NAME: &'static str = "plans_update";
    const SUMMARY: &'static str = "Patch a plan's key, name, description or status.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = UpdateInput;
    type Output = Plan;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let (plan_id, patch, expected_updated_at) = input.into_parts();
        let mut fields = Vec::new();
        if patch.name.is_some() {
            fields.push("name".to_string());
        }
        if patch.description.is_some() {
            fields.push("description".to_string());
        }
        if patch.status.is_some() {
            fields.push("status".to_string());
        }
        crate::change_with(
            async {
                let plan_id = resolve_plan_id(&mut *ctx, &plan_id).await?;
                update_plan(&mut *ctx, &plan_id, &patch, expected_updated_at.as_deref()).await
            },
            move |output| {
                let activity = vec![crate::effects::plan(
                    &PlanIdRef::from(output.id.clone()),
                    fields,
                    Vec::new(),
                )];
                (activity, vec![xboct_log_core::Entity::Plans])
            },
        )
        .await
    }
}

pub struct PlansDelete;

impl Op for PlansDelete {
    const NAME: &'static str = "plans_delete";
    const SUMMARY: &'static str = "Soft-delete a plan by plan_id (short key 'PL-1' or UUID).";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = PlanIdInput;
    type Output = Plan;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                let plan_id = resolve_plan_id(&mut *ctx, &input.plan_id).await?;
                delete_plan(&mut *ctx, &plan_id).await
            },
            move |output| {
                let __entries = vec![crate::effects::plan(
                    &PlanIdRef::from(output.id.clone()),
                    crate::effects::strings(&["deleted_at"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Plans];
                (__entries, __entities)
            },
        )
        .await
    }
}

pub struct PlansRestore;

impl Op for PlansRestore {
    const NAME: &'static str = "plans_restore";
    const SUMMARY: &'static str = "Restore a soft-deleted plan by plan_id (short key 'PL-1' or UUID) with all its items, positions, notes and document links.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = PlanIdInput;
    type Output = Plan;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                let plan_id = resolve_plan_id(&mut *ctx, &input.plan_id).await?;
                restore_plan(&mut *ctx, &plan_id).await
            },
            move |output| {
                let __entries = vec![crate::effects::plan(
                    &PlanIdRef::from(output.id.clone()),
                    crate::effects::strings(&["deleted_at"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Plans];
                (__entries, __entities)
            },
        )
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemInput {
    #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
    pub plan_id: PlanIdRef,
    #[schemars(description = "Full task id, e.g. 'LOG-42'.")]
    pub task_id: TaskKey,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemsInput {
    #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
    pub plan_id: PlanIdRef,
    #[schemars(description = "Full task ids, e.g. ['LOG-42', 'LOG-43']. Existing roots are kept.")]
    pub task_ids: Vec<TaskKey>,
}

pub struct PlansItemsAdd;

impl Op for PlansItemsAdd {
    const NAME: &'static str = "plans_items_add";
    const SUMMARY: &'static str =
        "Add tasks or epics as plan roots in one call; returns all plan members.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;

    type Input = ItemsInput;
    type Output = Items<PlanItem>;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let scope = call.read_scope();
        let plan_id = input.plan_id.clone();
        let task_ids = input.task_ids.clone();
        async move {
            let id = resolve_plan_id(&mut *call, &plan_id).await?;
            require_plan(&mut *call, &scope, &id).await?;
            for key in &task_ids {
                call.authorize_task_write(key).await?;
            }
            Ok(())
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let plan_id = input.plan_id.clone();
        crate::change_with(
            async {
                let scope = ctx.read_scope();
                let plan_id = resolve_plan_id(&mut *ctx, &input.plan_id).await?;
                let items = add_plan_items(&mut *ctx, &plan_id, &input.task_ids)
                    .await?
                    .into_iter()
                    .filter(|item| scope.allows(&item.project_id))
                    .collect();
                Ok(Items { items })
            },
            move |_output| {
                (
                    vec![crate::effects::plan(
                        &plan_id,
                        crate::effects::strings(&["items"]),
                        Vec::new(),
                    )],
                    vec![xboct_log_core::Entity::Plans],
                )
            },
        )
        .await
    }
}

pub struct PlansItemsList;

impl Op for PlansItemsList {
    const NAME: &'static str = "plans_items_list";
    const SUMMARY: &'static str =
        "List plan members in execution order, with epics and closed tasks hidden by default.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = xboct_log_core::PlanItemsQuery;
    type Output = TaskList;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            query_plan_items(&mut *ctx, &scope, &input).await
        })
        .await
    }
}

pub struct PlansItemsRemove;

impl Op for PlansItemsRemove {
    const NAME: &'static str = "plans_items_remove";
    const SUMMARY: &'static str = "Remove one root task or epic from a plan by plan_id (short key 'PL-1' or UUID) and task_id.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;

    type Input = ItemInput;
    type Output = Option<PlanItem>;

    fn authorize(
        call: &mut crate::Call<'_>,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        let scope = call.read_scope();
        let plan_id = input.plan_id.clone();
        let task_id = input.task_id.clone();
        async move {
            let id = resolve_plan_id(&mut *call, &plan_id).await?;
            require_plan(&mut *call, &scope, &id).await?;
            call.authorize_task_write(&task_id).await
        }
    }

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let plan_id = input.plan_id.clone();
        crate::change_with(
            async {
                let scope = ctx.read_scope();
                let plan_id = resolve_plan_id(&mut *ctx, &input.plan_id).await?;
                let removed = remove_plan_item(&mut *ctx, &plan_id, &input.task_id).await?;
                Ok(removed.filter(|item| scope.allows(&item.project_id)))
            },
            move |output| {
                if output.is_none() {
                    return (Vec::new(), Vec::new());
                }
                (
                    vec![crate::effects::plan(
                        &plan_id,
                        crate::effects::strings(&["items"]),
                        Vec::new(),
                    )],
                    vec![xboct_log_core::Entity::Plans],
                )
            },
        )
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReorderInput {
    #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
    pub plan_id: PlanIdRef,
    #[schemars(
        description = "Every root of the plan in the new order, full 'PREFIX-NUMBER' ids. Children and blockers follow from the task graph."
    )]
    pub task_ids: Vec<TaskKey>,
}

pub struct PlansReorder;

impl Op for PlansReorder {
    const NAME: &'static str = "plans_reorder";
    const SUMMARY: &'static str =
        "Set the order of all plan members; task_ids lists every member once.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = ReorderInput;
    type Output = Items<PlanItem>;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let plan_id = input.plan_id.clone();
        crate::change_with(
            async {
                let plan_id = resolve_plan_id(&mut *ctx, &input.plan_id).await?;
                Ok(Items {
                    items: reorder_plan_items(&mut *ctx, &plan_id, &input.task_ids).await?,
                })
            },
            move |_output| {
                (
                    vec![crate::effects::plan(
                        &plan_id,
                        crate::effects::strings(&["items"]),
                        Vec::new(),
                    )],
                    vec![xboct_log_core::Entity::Plans],
                )
            },
        )
        .await
    }
}

pub struct PlansNotesList;

impl Op for PlansNotesList {
    const NAME: &'static str = "plans_notes_list";
    const SUMMARY: &'static str =
        "List the notes of one plan, oldest first; deleted notes are hidden.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = PlanIdInput;
    type Output = Items<PlanNote>;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            let plan_id = resolve_plan_id(&mut *ctx, &input.plan_id).await?;
            Ok(Items {
                items: list_plan_notes(&mut *ctx, &scope, &plan_id).await?,
            })
        })
        .await
    }
}

mod notes;
pub use notes::*;
