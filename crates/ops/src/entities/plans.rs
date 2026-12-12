use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use xboct_log_core::{
    IdempotencyKey, OneOrList, Plan, PlanIdRef, PlanItem, PlanNote, PlanNoteId, PlanOrder,
    PlanPatch, PlanStatus, PlanWithCounts, Result, TaskKey, TaskList, TaskListEntry, TextRevision,
    add_plan_items, add_plan_note, create_plan, delete_plan, delete_plan_note, edit_plan_note,
    get_task, list_deleted_plan_notes, list_deleted_plans, list_plan_note_revisions,
    list_plan_notes, list_plans, plan_counts, remove_plan_item, reorder_plan_items, require_plan,
    resolve_plan_id, restore_plan, restore_plan_note, update_plan, validate_limit, validate_offset,
};

use crate::{Ctx, Items, Kind, Op};

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PlansListInput {
    #[schemars(
        description = "Include soft-deleted plans alongside active ones. By default they are hidden."
    )]
    pub include_deleted: Option<bool>,
    #[schemars(description = "Return only soft-deleted plans. Overrides include_deleted.")]
    pub deleted_only: Option<bool>,
    #[schemars(
        description = "Return only plans with these statuses. Accepts one status or a list."
    )]
    pub status: Option<OneOrList<PlanStatus>>,
    #[schemars(
        description = "Keep only plans whose name or short key contains this text, case-insensitively (e.g. q='roadmap', q='PL-1')."
    )]
    pub q: Option<String>,
}

pub struct PlansList;

impl Op for PlansList {
    const NAME: &'static str = "plans_list";
    const SUMMARY: &'static str = "List all plans across every project: a plan has no project_id and its items may come from any project.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = PlansListInput;
    type Output = Items<PlanWithCounts>;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let mut plans = if input.deleted_only == Some(true) {
                list_deleted_plans(&ctx.db).await?
            } else {
                let mut plans = list_plans(&ctx.db).await?;
                if input.include_deleted == Some(true) {
                    plans.extend(list_deleted_plans(&ctx.db).await?);
                }
                plans
            };
            if let Some(status) = input.status {
                let statuses = status.into_vec();
                plans.retain(|plan| statuses.contains(&plan.status));
            }
            if let Some(q) = input.q {
                let needle = q.trim().to_lowercase();
                if !needle.is_empty() {
                    plans.retain(|plan| {
                        plan.name.to_lowercase().contains(&needle)
                            || plan.key.to_lowercase().contains(&needle)
                    });
                }
            }
            plans.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
            let counts = xboct_log_core::count_plan_items(&ctx.db).await?;
            Ok(Items {
                items: plans
                    .into_iter()
                    .map(|plan| {
                        let count = counts.get(&plan.id).copied().unwrap_or_default();
                        PlanWithCounts::new(plan, count)
                    })
                    .collect(),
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

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
            let plan = require_plan(&ctx.db, &plan_id).await?;
            let counts = plan_counts(&ctx.db, &plan.id).await?;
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
        crate::key_for_input::<Self, _>(input, input.force)
    }

    const NAME: &'static str = "plans_create";

    const SUMMARY: &'static str = "Create a global plan.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;

    type Input = CreateInput;
    type Output = Plan;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let mut fields = crate::effects::strings(&["name"]);
        if input.description.is_some() {
            fields.push("description".to_string());
        }
        if input.status.is_some() {
            fields.push("status".to_string());
        }
        crate::change(
            async {
                create_plan(
                    &ctx.db,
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
                Ok(crate::Change::changed(
                    output,
                    activity,
                    vec![xboct_log_core::Entity::Plans],
                ))
            },
        )
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateInput {
    #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
    pub plan_id: PlanIdRef,
    #[schemars(description = "Fields here override flat fields with the same name.")]
    #[serde(default)]
    pub patch: Option<PlanPatch>,
    #[serde(flatten)]
    pub flat: PlanPatch,
    pub expected_updated_at: Option<String>,
}

pub struct PlansUpdate;

impl Op for PlansUpdate {
    const NAME: &'static str = "plans_update";
    const SUMMARY: &'static str = "Patch a plan's key, name, description or status.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;

    type Input = UpdateInput;
    type Output = Plan;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let UpdateInput {
            plan_id,
            patch,
            flat,
            expected_updated_at,
        } = input;
        let patch = crate::merge_patch(flat, patch);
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
        crate::change(
            async {
                let plan_id = resolve_plan_id(&ctx.db, &plan_id).await?;
                update_plan(&ctx.db, &plan_id, &patch, expected_updated_at.as_deref()).await
            },
            move |output| {
                let activity = vec![crate::effects::plan(
                    &PlanIdRef::from(output.id.clone()),
                    fields,
                    Vec::new(),
                )];
                Ok(crate::Change::changed(
                    output,
                    activity,
                    vec![xboct_log_core::Entity::Plans],
                ))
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

    type Input = PlanIdInput;
    type Output = Plan;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
                delete_plan(&ctx.db, &plan_id).await
            },
            move |output| {
                let __entries = vec![crate::effects::plan(
                    &PlanIdRef::from(output.id.clone()),
                    crate::effects::strings(&["deleted_at"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Plans];
                Ok(crate::Change::changed(output, __entries, __entities))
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

    type Input = PlanIdInput;
    type Output = Plan;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
                restore_plan(&ctx.db, &plan_id).await
            },
            move |output| {
                let __entries = vec![crate::effects::plan(
                    &PlanIdRef::from(output.id.clone()),
                    crate::effects::strings(&["deleted_at"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Plans];
                Ok(crate::Change::changed(output, __entries, __entities))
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

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let plan_id = input.plan_id.clone();
        crate::change(
            async {
                let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
                Ok(Items {
                    items: add_plan_items(&ctx.db, &plan_id, &input.task_ids).await?,
                })
            },
            move |output| {
                Ok(crate::Change::changed(
                    output,
                    vec![crate::effects::plan(
                        &plan_id,
                        crate::effects::strings(&["items"]),
                        Vec::new(),
                    )],
                    vec![xboct_log_core::Entity::Plans],
                ))
            },
        )
        .await
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanItemsListInput {
    #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
    pub plan_id: PlanIdRef,
    #[serde(default)]
    #[schemars(
        description = "Return only unfinished tasks. Epics are hidden unless include_epics is true. Defaults to true."
    )]
    pub unfinished: Option<bool>,
    #[serde(default)]
    #[schemars(description = "Include epics in the result. Defaults to false.")]
    pub include_epics: Option<bool>,
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(default)]
    pub offset: Option<u32>,
}

pub struct PlansItemsList;

impl Op for PlansItemsList {
    const NAME: &'static str = "plans_items_list";
    const SUMMARY: &'static str =
        "List plan members in execution order, with epics and closed tasks hidden by default.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;

    type Input = PlanItemsListInput;
    type Output = TaskList;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
            require_plan(&ctx.db, &plan_id).await?;
            let order = PlanOrder::load(&ctx.db, &plan_id).await?;
            let mut tasks = Vec::new();
            for key in order.keys() {
                let task = get_task(&ctx.db, key.as_str()).await?;
                if (task.is_epic && input.include_epics != Some(true))
                    || (input.unfinished != Some(false) && task.status.is_closed())
                {
                    continue;
                }
                tasks.push(TaskListEntry::Full(task));
            }
            let total = tasks.len() as i64;
            let limit = validate_limit(input.limit.map(i64::from), 100, 1000)?.get();
            let offset = validate_offset(input.offset.map(i64::from))?.get();
            let page = tasks
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect::<Vec<_>>();
            let size = page.len();
            let next_offset = if offset + (size as i64) < total {
                Some(offset + size as i64)
            } else {
                None
            };
            Ok(TaskList {
                items: page,
                total,
                offset,
                size,
                page_size: limit,
                next_offset,
            })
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

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let plan_id = input.plan_id.clone();
        crate::change(
            async {
                let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
                remove_plan_item(&ctx.db, &plan_id, &input.task_id).await
            },
            move |output| {
                if output.is_none() {
                    return Ok(crate::Change::plain(output));
                }
                Ok(crate::Change::changed(
                    output,
                    vec![crate::effects::plan(
                        &plan_id,
                        crate::effects::strings(&["items"]),
                        Vec::new(),
                    )],
                    vec![xboct_log_core::Entity::Plans],
                ))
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

    type Input = ReorderInput;
    type Output = Items<PlanItem>;

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let plan_id = input.plan_id.clone();
        crate::change(
            async {
                let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
                Ok(Items {
                    items: reorder_plan_items(&ctx.db, &plan_id, &input.task_ids).await?,
                })
            },
            move |output| {
                Ok(crate::Change::changed(
                    output,
                    vec![crate::effects::plan(
                        &plan_id,
                        crate::effects::strings(&["items"]),
                        Vec::new(),
                    )],
                    vec![xboct_log_core::Entity::Plans],
                ))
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

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
            Ok(Items {
                items: list_plan_notes(&ctx.db, &plan_id).await?,
            })
        })
        .await
    }
}

mod notes;
pub use notes::*;
