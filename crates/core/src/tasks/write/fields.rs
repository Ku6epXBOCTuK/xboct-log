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
