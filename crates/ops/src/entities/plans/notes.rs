use super::*;
use crate::CommandOutcome;

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoteInput {
    #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
    pub plan_id: PlanIdRef,
    #[schemars(description = "Full task id, e.g. 'LOG-42'.")]
    pub task_id: TaskKey,
    pub body: String,
    #[schemars(
        description = xboct_log_core::IDEMPOTENT_DESCRIPTION
    )]
    #[serde(default)]
    pub force: bool,
}

pub struct PlansNotesAdd;

impl Op for PlansNotesAdd {
    fn idempotency(
        ctx: &Ctx,
        input: &Self::Input,
    ) -> impl std::future::Future<Output = Result<Option<IdempotencyKey>>> + Send {
        let _ = ctx;
        crate::key_for_input::<Self, _>(ctx, input, input.force)
    }

    const NAME: &'static str = "plans_notes_add";

    const SUMMARY: &'static str = "Add a Markdown note to an item of a plan.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = NoteInput;
    type Output = PlanNote;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        let plan_id = input.plan_id.clone();
        crate::change_with(
            async {
                let plan_id = resolve_plan_id(&mut *ctx, &input.plan_id).await?;
                add_plan_note(&mut *ctx, &plan_id, &input.task_id, &input.body).await
            },
            move |_output| {
                (
                    vec![crate::effects::plan(
                        &plan_id,
                        crate::effects::strings(&["notes"]),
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
pub struct EditNoteInput {
    pub note_id: PlanNoteId,
    pub body: String,
    #[schemars(
        description = "Expected current note version: edited_at, or created_at before the first edit. Pass it to reject a stale edit."
    )]
    pub expected_edited_at: Option<String>,
}

pub struct PlansNotesEdit;

impl Op for PlansNotesEdit {
    const NAME: &'static str = "plans_notes_edit";
    const SUMMARY: &'static str = "Replace the body of a plan note by note_id.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = EditNoteInput;
    type Output = PlanNote;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async {
                edit_plan_note(
                    &mut *ctx,
                    &input.note_id,
                    &input.body,
                    input.expected_edited_at.as_deref(),
                )
                .await
            },
            move |output| {
                let __entries = vec![crate::effects::plan(
                    &PlanIdRef::from(output.plan_id.clone()),
                    crate::effects::strings(&["notes"]),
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
pub struct DeleteNoteInput {
    pub note_id: PlanNoteId,
}

pub struct PlansNotesDelete;

impl Op for PlansNotesDelete {
    const NAME: &'static str = "plans_notes_delete";
    const SUMMARY: &'static str = "Soft-delete a plan note by id.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = DeleteNoteInput;
    type Output = PlanNote;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async { delete_plan_note(&mut *ctx, &input.note_id).await },
            move |output| {
                let __entries = vec![crate::effects::plan(
                    &PlanIdRef::from(output.plan_id.clone()),
                    crate::effects::strings(&["notes"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Plans];
                (__entries, __entities)
            },
        )
        .await
    }
}

pub struct PlansNotesRestore;

impl Op for PlansNotesRestore {
    const NAME: &'static str = "plans_notes_restore";
    const SUMMARY: &'static str =
        "Restore a soft-deleted plan note by note_id with its body and revisions.";
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = DeleteNoteInput;
    type Output = PlanNote;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::change_with(
            async { restore_plan_note(&mut *ctx, &input.note_id).await },
            move |output| {
                let __entries = vec![crate::effects::plan(
                    &PlanIdRef::from(output.plan_id.clone()),
                    crate::effects::strings(&["notes"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Plans];
                (__entries, __entities)
            },
        )
        .await
    }
}

pub struct PlansNotesDeletedList;

impl Op for PlansNotesDeletedList {
    const NAME: &'static str = "plans_notes_deleted_list";
    const SUMMARY: &'static str = "List the soft-deleted notes of one plan, newest first.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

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
                items: list_deleted_plan_notes(&mut *ctx, &scope, &plan_id).await?,
            })
        })
        .await
    }
}

pub struct PlansNotesRevisionsList;

impl Op for PlansNotesRevisionsList {
    const NAME: &'static str = "plans_notes_revisions_list";
    const SUMMARY: &'static str = "List the earlier bodies of a plan note, newest first.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DeleteNoteInput;
    type Output = Items<TextRevision>;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: Self::Input,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let scope = ctx.read_scope();
            Ok(Items {
                items: list_plan_note_revisions(&mut *ctx, &scope, &input.note_id).await?,
            })
        })
        .await
    }
}
