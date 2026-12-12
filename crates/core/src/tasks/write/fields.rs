use super::*;

pub(crate) struct TaskFieldValues<'a> {
    pub title: &'a str,
    pub due_at: PatchField<&'a str>,
    pub blocked_reason: PatchField<&'a str>,
    pub status: Status,
    pub is_epic: bool,
    pub epic_id: Option<&'a TaskKey>,
}

pub(crate) struct NormalizedTaskFields {
    pub title: String,
    pub due_at: PatchField<String>,
    pub blocked_reason: PatchField<String>,
}

impl NormalizedTaskFields {
    pub(crate) fn from_values(values: TaskFieldValues<'_>) -> Result<Self> {
        let title = values.title.trim();
        if title.is_empty() {
            return Err(AppError::validation("task title is required"));
        }
        if values.is_epic && values.epic_id.is_some() {
            return Err(AppError::validation(
                "epics are flat: an epic cannot belong to another epic, leave epic_id unset",
            ));
        }

        Ok(Self {
            title: title.to_string(),
            due_at: values
                .due_at
                .try_map(|raw| normalize_due_date(Some(raw)))?
                .flatten(),
            blocked_reason: values
                .blocked_reason
                .try_map(|raw| {
                    let reason = empty_to_null(Some(raw));
                    if let Some(reason) = &reason {
                        if reason.chars().count() > BLOCKED_REASON_MAX_LENGTH {
                            return Err(AppError::validation(format!(
                                "blocked_reason is too long: {} characters, max {BLOCKED_REASON_MAX_LENGTH}",
                                reason.chars().count()
                            )));
                        }
                        if values.status != Status::Blocked {
                            return Err(AppError::validation(
                                "blocked_reason is only allowed on a blocked task",
                            ));
                        }
                    }
                    Ok(reason)
                })?
                .flatten(),
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct TaskColumns {
    pub title: String,
    pub description: String,
    pub status: Status,
    pub priority: Priority,
    pub is_epic: bool,
    pub epic_id: Option<TaskKey>,
    pub scope_id: Option<ScopeId>,
    pub code_path: Option<String>,
    pub code_symbol: Option<String>,
    pub tags: Vec<TagName>,
    pub estimate: Option<Estimate>,
    pub assignee: Option<AssigneeName>,
    pub due_at: Option<String>,
    pub blocked_reason: Option<String>,
    pub closed_at: Option<String>,
    pub closed_reason: Option<String>,
    pub blocked_from_status: Option<String>,
    pub auto_closed: bool,
    pub updated_at: String,
}

impl From<&Task> for TaskColumns {
    fn from(task: &Task) -> Self {
        Self {
            title: task.title.clone(),
            description: task.description.clone().unwrap_or_default(),
            status: task.status,
            priority: task.priority,
            is_epic: task.is_epic,
            epic_id: task.epic_id.clone(),
            scope_id: task.scope_id,
            code_path: task.code_path.clone(),
            code_symbol: task.code_symbol.clone(),
            tags: task.tags.clone(),
            estimate: task.estimate,
            assignee: task.assignee.clone(),
            due_at: task.due_at.clone(),
            blocked_reason: task.blocked_reason.clone(),
            closed_at: task.closed_at.clone(),
            closed_reason: task.closed_reason.clone(),
            blocked_from_status: None,
            auto_closed: false,
            updated_at: task.updated_at.clone(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct TaskChanges {
    pub changes: Vec<FieldDelta>,
    pub description_changed: bool,
}

impl TaskColumns {
    pub(crate) fn diff(before: &Self, after: &Self) -> TaskChanges {
        let mut result = TaskChanges::default();
        for field in TaskField::ALL {
            let entry = match field {
                TaskField::Description => {
                    result.description_changed = before.description != after.description;
                    None
                }
                TaskField::Title => value_change(*field, &before.title, &after.title),
                TaskField::Status => value_change(*field, &before.status, &after.status),
                TaskField::Priority => value_change(*field, &before.priority, &after.priority),
                TaskField::IsEpic => value_change(*field, &before.is_epic, &after.is_epic),
                TaskField::EpicId => option_change(
                    *field,
                    &before.epic_id.as_ref().map(TaskKey::as_str),
                    &after.epic_id.as_ref().map(TaskKey::as_str),
                ),
                TaskField::ScopeId => option_change(*field, &before.scope_id, &after.scope_id),
                TaskField::CodePath => option_change(*field, &before.code_path, &after.code_path),
                TaskField::CodeSymbol => {
                    option_change(*field, &before.code_symbol, &after.code_symbol)
                }
                TaskField::Tags => {
                    let mut before = before.tags.clone();
                    let mut after = after.tags.clone();
                    before.sort();
                    after.sort();
                    (before != after).then(|| change(*field, json!(before), json!(after)))
                }
                TaskField::Estimate => option_change(
                    *field,
                    &before.estimate.as_ref().map(|value| value.as_str()),
                    &after.estimate.as_ref().map(|value| value.as_str()),
                ),
                TaskField::Assignee => option_change(*field, &before.assignee, &after.assignee),
                TaskField::DueAt => option_change(*field, &before.due_at, &after.due_at),
                TaskField::ClosedReason => {
                    option_change(*field, &before.closed_reason, &after.closed_reason)
                }
                TaskField::BlockedReason => {
                    option_change(*field, &before.blocked_reason, &after.blocked_reason)
                }
                TaskField::ClosedAt
                | TaskField::BlockedBy
                | TaskField::RelatesTo
                | TaskField::Duplicates
                | TaskField::DeletedAt => None,
            };
            if let Some(entry) = entry {
                result.changes.push(entry);
            }
        }
        result
    }
}

fn value_change<T: PartialEq + Serialize>(
    field: TaskField,
    before: &T,
    after: &T,
) -> Option<FieldDelta> {
    (before != after).then(|| change(field, json!(before), json!(after)))
}

fn option_change<T: PartialEq + Serialize>(
    field: TaskField,
    before: &Option<T>,
    after: &Option<T>,
) -> Option<FieldDelta> {
    (before != after).then(|| change(field, json!(before), json!(after)))
}

pub(crate) fn normalize_due_date(value: Option<&str>) -> Result<Option<String>> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return Ok(Some(date.format("%Y-%m-%d").to_string()));
    }
    let parsed = chrono::DateTime::parse_from_rfc3339(trimmed)
        .map_err(|_| AppError::validation(format!("invalid due date: {raw}")))?;
    Ok(Some(
        parsed
            .with_timezone(&chrono::Utc)
            .date_naive()
            .format("%Y-%m-%d")
            .to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_blank_dates_and_timestamps() {
        assert_eq!(normalize_due_date(None), Ok(None));
        assert_eq!(normalize_due_date(Some("")), Ok(None));
        assert_eq!(normalize_due_date(Some("   ")), Ok(None));
        assert_eq!(
            normalize_due_date(Some("2026-12-01")),
            Ok(Some("2026-12-01".to_string()))
        );
        assert_eq!(
            normalize_due_date(Some("2026-12-01T23:30:00+03:00")),
            Ok(Some("2026-12-01".to_string()))
        );
    }

    #[test]
    fn rejects_an_unparseable_due_date() {
        let error = normalize_due_date(Some("tomorrow")).expect_err("due date");
        assert_eq!(error.message(), "invalid due date: tomorrow");
    }
}
