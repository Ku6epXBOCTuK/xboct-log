use super::{AppErrorDomain, AppErrorKind, ConflictReason};

#[derive(Debug, thiserror::Error)]
pub enum PlansError {
    #[error("plan name is required")]
    NameRequired,
    #[error("plan {plan_id} has a blocking cycle: {cycle}")]
    BlockingCycle { plan_id: String, cycle: String },
    #[error("order of {before} and {after} conflicts with epic or blocking links")]
    OrderConflict { before: String, after: String },
    #[error("plan {plan_id} has {members} members, reorder lists {keys}")]
    ReorderCountMismatch {
        plan_id: String,
        members: usize,
        keys: usize,
    },
    #[error("key {key} is not a member of plan {plan_id}")]
    KeyNotMember { key: String, plan_id: String },
    #[error("duplicate key {key} in reorder")]
    DuplicateReorderKey { key: String },
    #[error(
        "task {key} is not an item of plan {plan_id}; add it to the plan with plans_items_add, then retry plans_notes_add"
    )]
    TaskNotPlanItem { key: String, plan_id: String },
    #[error("note body is required")]
    NoteBodyRequired,
    #[error("plan key {key} already in use")]
    KeyInUse { key: String },
}

impl AppErrorDomain for PlansError {
    fn kind(&self) -> AppErrorKind {
        match self {
            Self::NameRequired
            | Self::BlockingCycle { .. }
            | Self::OrderConflict { .. }
            | Self::ReorderCountMismatch { .. }
            | Self::KeyNotMember { .. }
            | Self::DuplicateReorderKey { .. }
            | Self::TaskNotPlanItem { .. }
            | Self::NoteBodyRequired => AppErrorKind::Validation,
            Self::KeyInUse { .. } => AppErrorKind::Conflict,
        }
    }

    fn reason(&self) -> Option<ConflictReason> {
        None
    }
}
