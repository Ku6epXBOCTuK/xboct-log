use super::*;

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoteInput {
    #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
    pub plan_id: PlanIdRef,
    #[schemars(description = "Full task id, e.g. 'LOG-42'.")]
    pub task_id: TaskKey,
    pub body: String,
    #[schemars(
        description = "Create a new record even when an identical one was created recently. Repeats within the idempotency window return the stored result by default."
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
        crate::key_for_input::<Self, _>(input, input.force)
    }

    const NAME: OpName = OpName::PlansNotesAdd;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;

    type Input = NoteInput;
    type Output = PlanNote;

    fn description() -> &'static str {
        crate::descriptions::PLANS_NOTES_ADD
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        let plan_id = input.plan_id.clone();
        crate::change(
            async {
                let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
                add_plan_note(&ctx.db, &plan_id, &input.task_id, &input.body).await
            },
            move |output| {
                Ok(crate::Change::changed(
                    output,
                    vec![crate::effects::plan(
                        &plan_id,
                        crate::effects::strings(&["notes"]),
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
    const NAME: OpName = OpName::PlansNotesEdit;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;

    type Input = EditNoteInput;
    type Output = PlanNote;

    fn description() -> &'static str {
        crate::descriptions::PLANS_NOTES_EDIT
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async {
                edit_plan_note(
                    &ctx.db,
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
                Ok(crate::Change::changed(output, __entries, __entities))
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
    const NAME: OpName = OpName::PlansNotesDelete;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DeleteNoteInput;
    type Output = PlanNote;

    fn description() -> &'static str {
        crate::descriptions::PLANS_NOTES_DELETE
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async { delete_plan_note(&ctx.db, &input.note_id).await },
            move |output| {
                let __entries = vec![crate::effects::plan(
                    &PlanIdRef::from(output.plan_id.clone()),
                    crate::effects::strings(&["notes"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Plans];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

pub struct PlansNotesRestore;

impl Op for PlansNotesRestore {
    const NAME: OpName = OpName::PlansNotesRestore;
    const KIND: Kind = Kind::Command;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DeleteNoteInput;
    type Output = PlanNote;

    fn description() -> &'static str {
        crate::descriptions::PLANS_NOTES_RESTORE
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::change(
            async { restore_plan_note(&ctx.db, &input.note_id).await },
            move |output| {
                let __entries = vec![crate::effects::plan(
                    &PlanIdRef::from(output.plan_id.clone()),
                    crate::effects::strings(&["notes"]),
                    Vec::new(),
                )];
                let __entities = vec![xboct_log_core::Entity::Plans];
                Ok(crate::Change::changed(output, __entries, __entities))
            },
        )
        .await
    }
}

pub struct PlansNotesDeletedList;

impl Op for PlansNotesDeletedList {
    const NAME: OpName = OpName::PlansNotesDeletedList;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = PlanIdInput;
    type Output = Items<PlanNote>;

    fn description() -> &'static str {
        crate::descriptions::PLANS_NOTES_DELETED_LIST
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            let plan_id = resolve_plan_id(&ctx.db, &input.plan_id).await?;
            Ok(Items {
                items: list_deleted_plan_notes(&ctx.db, &plan_id).await?,
            })
        })
        .await
    }
}

pub struct PlansNotesRevisionsList;

impl Op for PlansNotesRevisionsList {
    const NAME: OpName = OpName::PlansNotesRevisionsList;
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;

    type Input = DeleteNoteInput;
    type Output = Items<TextRevision>;

    fn description() -> &'static str {
        crate::descriptions::PLANS_NOTES_REVISIONS_LIST
    }

    async fn run(ctx: &Ctx, input: Self::Input) -> Result<crate::Change<Self::Output>> {
        crate::plain(async {
            Ok(Items {
                items: list_plan_note_revisions(&ctx.db, &input.note_id).await?,
            })
        })
        .await
    }
}
