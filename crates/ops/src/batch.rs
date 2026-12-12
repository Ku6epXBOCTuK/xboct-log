use schemars::JsonSchema;
use serde::{Serialize, Serializer};
use xboct_log_core::{
    AppError, AppErrorKind, Attachment, Created, FieldDelta, ReleasedLink, Result, Task, Tx,
    UpdateOutcome,
};

use crate::Call;

#[derive(Debug, Serialize, JsonSchema)]
pub struct BatchError {
    kind: AppErrorKind,
    message: String,
}

fn serialize_ok<S: Serializer>(_: &(), serializer: S) -> std::result::Result<S::Ok, S::Error> {
    serializer.serialize_bool(true)
}

fn serialize_failed<S: Serializer>(_: &(), serializer: S) -> std::result::Result<S::Ok, S::Error> {
    serializer.serialize_bool(false)
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BatchOk {
    pub(crate) index: usize,
    pub(crate) id: Option<String>,
    #[serde(serialize_with = "serialize_ok")]
    #[schemars(with = "bool")]
    ok: (),
    pub(crate) task: Task,
    pub(crate) changes: Vec<FieldDelta>,
    pub(crate) released: Vec<ReleasedLink>,
    pub(crate) warnings: Vec<String>,
    #[serde(skip)]
    #[schemars(skip)]
    pub(crate) attachments: Vec<Attachment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) closed_epic: Option<Task>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reopened_epic: Option<Task>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BatchFailure {
    pub(crate) index: usize,
    pub(crate) id: Option<String>,
    #[serde(serialize_with = "serialize_failed")]
    #[schemars(with = "bool")]
    ok: (),
    pub(crate) error: BatchError,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum BatchItem {
    Ok(Box<BatchOk>),
    Failed(BatchFailure),
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BatchSummary {
    pub(crate) items: Vec<BatchItem>,
    pub(crate) succeeded: i64,
    pub(crate) failed: i64,
}

pub(crate) struct ItemError {
    pub(crate) id: Option<String>,
    pub(crate) error: AppError,
}

pub(crate) fn created_ok(index: usize, created: Created, changes: Vec<FieldDelta>) -> BatchOk {
    BatchOk {
        index,
        id: Some(created.task.id.to_string()),
        ok: (),
        task: created.task,
        changes,
        released: created.released,
        warnings: created.warnings,
        attachments: created.attachments,
        closed_epic: None,
        reopened_epic: None,
    }
}

pub(crate) fn updated_ok(
    index: usize,
    id: &str,
    outcome: UpdateOutcome,
    warnings: Vec<String>,
) -> BatchOk {
    BatchOk {
        index,
        id: Some(id.to_string()),
        ok: (),
        task: outcome.task,
        changes: outcome.changes,
        released: outcome.released,
        warnings,
        attachments: Vec::new(),
        closed_epic: outcome.closed_epic,
        reopened_epic: outcome.reopened_epic,
    }
}

pub(crate) fn validate_items(count: usize) -> Result<()> {
    if (1..=100).contains(&count) {
        Ok(())
    } else {
        Err(AppError::validation(
            "items must contain between 1 and 100 entries",
        ))
    }
}

pub(crate) fn batch_error(index: usize, id: Option<&str>, error: &AppError) -> BatchItem {
    BatchItem::Failed(BatchFailure {
        index,
        id: id.map(str::to_string),
        ok: (),
        error: BatchError {
            kind: error.kind(),
            message: error.message().to_string(),
        },
    })
}

fn summary(items: Vec<BatchItem>) -> BatchSummary {
    let succeeded = items
        .iter()
        .filter(|item| matches!(item, BatchItem::Ok(_)))
        .count() as i64;
    let failed = items.len() as i64 - succeeded;
    BatchSummary {
        items,
        succeeded,
        failed,
    }
}

pub(crate) async fn run_items<I, S: ?Sized, F>(
    call: &mut Call<'_>,
    count: usize,
    items: I,
    state: &S,
    run: F,
) -> Result<BatchSummary>
where
    I: IntoIterator,
    F: AsyncFnMut(&mut Tx, usize, I::Item, &S) -> Result<BatchOk, ItemError>,
{
    validate_items(count)?;
    let results = call.tx()?.map_items(items, state, run).await?;
    let mut mapped = Vec::with_capacity(results.len());
    for (index, result) in results.into_iter().enumerate() {
        match result {
            Ok(ok) => mapped.push(BatchItem::Ok(Box::new(ok))),
            Err(ItemError { id, error }) => mapped.push(batch_error(index, id.as_deref(), &error)),
        }
    }
    Ok(summary(mapped))
}
