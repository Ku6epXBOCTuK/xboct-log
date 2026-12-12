use schemars::JsonSchema;

use serde::{Deserialize, Serialize};
use serde_json::json;

use xboct_log_core::{
    AppError, Closed, ClosedReason, Created, Deleted, Entity, FieldSelection, IdempotencyKey,
    LinkMutation, LinkType, Linked, NewTask, ProjectId, Result, RevisionsPage, Task, TaskField,
    TaskKey, TaskList, TaskMany, TaskPatch, TaskStats, TaskUpdate, Updated, add_link_outcome,
    close_task, close_task_detailed, count_epic_children_by_status, create_task,
    effects::link_effects, get_task, link_report, list_tasks, remove_link_outcome, update_task,
    validate_limit, validate_offset, warnings_for,
};

use crate::batch::{BatchOk, BatchSummary, ItemError, created_ok, run_items, updated_ok};
use crate::{Ctx, Kind, Op};

mod batch;
mod extra;
mod lifecycle;
mod links;
mod query;
pub use batch::*;
pub use extra::*;
pub use lifecycle::*;
pub use links::*;
pub use query::*;
