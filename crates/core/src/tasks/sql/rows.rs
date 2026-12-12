use super::*;
use crate::{AssigneeName, PlanId};

pub(crate) fn row_to_task(
    row: TaskRow,
    tags: Vec<TagName>,
    blocking: BlockingInfo,
) -> Result<Task> {
    let key = format!("{}-{}", row.project_prefix, row.number);
    let entity = format!("task {key}");
    let status = Status::parse_db(&row.status, &entity)?;
    let priority = Priority::parse_db(&row.priority, &entity)?;
    Ok(Task {
        id: TaskKey::from(key),
        project_id: ProjectId::from(row.project_id),
        number: Seq::from(row.number),
        title: row.title,
        description: Some(row.description),
        status,
        priority,
        is_epic: row.is_epic == 1,
        epic_id: row.epic_key.map(TaskKey::from),
        scope_id: row.scope_id.map(ScopeId::from),
        code_path: row.code_path,
        code_symbol: row.code_symbol,
        tags,
        estimate: row.estimate.as_deref().and_then(Estimate::from_db),
        assignee: row.assignee.map(AssigneeName::new),
        due_at: row.due_at,
        attachments_count: row.attachments_count,
        created_at: row.created_at,
        updated_at: row.updated_at,
        closed_at: row.closed_at,
        closed_reason: row.closed_reason,
        blocked_reason: row.blocked_reason,
        deleted_at: row.deleted_at,
        project_name: row.project_name,
        scope_name: row.scope_name,
        short_description: None,
        blocked_by: blocking.blocked_by,
        blocks: blocking.blocks,
        relates_to: blocking.relates_to,
        duplicates: blocking.duplicates,
        duplicated_by: blocking.duplicated_by,
        children_counts: None,
        plan_ids: Vec::new(),
        plan_names: None,
    })
}

pub(crate) async fn tags_for_tasks(
    mut sql: impl Sql,
    keys: &[String],
) -> Result<HashMap<String, Vec<TagName>>> {
    let mut conn = sql.conn().await?;
    let mut tags: HashMap<String, Vec<TagName>> = HashMap::new();
    if keys.is_empty() {
        return Ok(tags);
    }
    let keys = serde_json::to_string(keys)?;
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT keys.key AS task_key, task_tags.tag FROM task_tags
         JOIN tasks ON tasks.id = task_tags.task_id
         JOIN task_keys keys ON keys.task_id = tasks.id
         WHERE keys.key IN (SELECT value FROM json_each(?))
         ORDER BY task_tags.tag",
    )
    .bind(keys)
    .fetch_all(&mut *conn)
    .await?;
    for (key, tag) in rows {
        tags.entry(key).or_default().push(TagName::from(tag));
    }
    Ok(tags)
}

pub(crate) async fn plan_ids_for(
    mut sql: impl Sql,
    keys: &[String],
) -> Result<HashMap<String, Vec<PlanId>>> {
    let mut conn = sql.conn().await?;
    let mut plans: HashMap<String, Vec<PlanId>> = HashMap::new();
    if keys.is_empty() {
        return Ok(plans);
    }
    let keys = serde_json::to_string(keys)?;
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT keys.key AS task_key, pi.plan_id FROM plan_members pi
         JOIN tasks ON tasks.id = pi.task_id
         JOIN task_keys keys ON keys.task_id = tasks.id
         JOIN plans ON plans.id = pi.plan_id
         WHERE plans.deleted_at IS NULL
             AND keys.key IN (SELECT value FROM json_each(?))
         ORDER BY pi.plan_id",
    )
    .bind(&keys)
    .fetch_all(&mut *conn)
    .await?;
    for (key, plan_id) in rows {
        plans.entry(key).or_default().push(PlanId::parse(&plan_id)?);
    }
    Ok(plans)
}

pub(crate) async fn plan_names_for(
    mut sql: impl Sql,
    keys: &[String],
) -> Result<HashMap<String, Vec<PlanRef>>> {
    let mut conn = sql.conn().await?;
    let mut plans: HashMap<String, Vec<PlanRef>> = HashMap::new();
    if keys.is_empty() {
        return Ok(plans);
    }
    let keys = serde_json::to_string(keys)?;
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT keys.key AS task_key, plans.id, plans.name FROM plan_members pi
         JOIN tasks ON tasks.id = pi.task_id
         JOIN task_keys keys ON keys.task_id = tasks.id
         JOIN plans ON plans.id = pi.plan_id
         WHERE plans.deleted_at IS NULL
             AND keys.key IN (SELECT value FROM json_each(?))
         ORDER BY plans.name, plans.id",
    )
    .bind(&keys)
    .fetch_all(&mut *conn)
    .await?;
    for (key, id, name) in rows {
        plans.entry(key).or_default().push(PlanRef {
            id: PlanId::parse(&id)?,
            name,
        });
    }
    Ok(plans)
}

pub(crate) async fn blocking_info_for(
    mut sql: impl Sql,
    keys: &[String],
) -> Result<HashMap<String, BlockingInfo>> {
    let mut conn = sql.conn().await?;
    let mut info: HashMap<String, BlockingInfo> = keys
        .iter()
        .map(|key| (key.clone(), BlockingInfo::default()))
        .collect();
    if keys.is_empty() {
        return Ok(info);
    }
    let keys = serde_json::to_string(keys)?;
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT l.link_type, source_keys.key AS source_key, target_keys.key AS target_key FROM task_links l
         JOIN tasks source ON source.id = l.source_task_id AND source.deleted_at IS NULL
         JOIN task_keys source_keys ON source_keys.task_id = source.id
         JOIN tasks target ON target.id = l.target_task_id AND target.deleted_at IS NULL
         JOIN task_keys target_keys ON target_keys.task_id = target.id
         WHERE target_keys.key IN (SELECT value FROM json_each(?))
             OR source_keys.key IN (SELECT value FROM json_each(?))",
    )
    .bind(&keys)
    .bind(&keys)
    .fetch_all(&mut *conn)
    .await?;
    for (link_type, source, target) in rows {
        match link_type.as_str() {
            "blocks" => {
                if let Some(entry) = info.get_mut(&target) {
                    entry.blocked_by.push(TaskKey::from(source.clone()));
                }
                if let Some(entry) = info.get_mut(&source) {
                    entry.blocks.push(TaskKey::from(target.clone()));
                }
            }
            "relates_to" => {
                if let Some(entry) = info.get_mut(&source) {
                    entry.relates_to.push(TaskKey::from(target.clone()));
                }
                if let Some(entry) = info.get_mut(&target) {
                    entry.relates_to.push(TaskKey::from(source.clone()));
                }
            }
            "duplicates" => {
                if let Some(entry) = info.get_mut(&source) {
                    entry.duplicates.push(TaskKey::from(target.clone()));
                }
                if let Some(entry) = info.get_mut(&target) {
                    entry.duplicated_by.push(TaskKey::from(source.clone()));
                }
            }
            _ => {}
        }
    }
    for entry in info.values_mut() {
        entry.blocked_by.sort();
        entry.blocks.sort();
        entry.relates_to.sort();
        entry.duplicates.sort();
        entry.duplicated_by.sort();
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task_row(status: &str, priority: &str) -> TaskRow {
        TaskRow {
            project_prefix: "LOG".into(),
            project_id: "log".into(),
            number: 1,
            title: "Task".into(),
            description: String::new(),
            status: status.into(),
            priority: priority.into(),
            is_epic: 0,
            scope_id: None,
            code_path: None,
            code_symbol: None,
            estimate: None,
            assignee: None,
            due_at: None,
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: "2026-01-01T00:00:00.000Z".into(),
            closed_at: None,
            closed_reason: None,
            blocked_reason: None,
            deleted_at: None,
            epic_key: None,
            attachments_count: 0,
            project_name: None,
            scope_name: None,
        }
    }

    #[test]
    fn reads_valid_status_and_priority() {
        let task = row_to_task(
            task_row("in-progress", "critical"),
            Vec::new(),
            BlockingInfo::default(),
        )
        .unwrap();
        assert_eq!(task.status, Status::InProgress);
        assert_eq!(task.priority, Priority::Critical);
    }

    #[test]
    fn rejects_unknown_status_and_priority() {
        let status = row_to_task(
            task_row("bogus", "low"),
            Vec::new(),
            BlockingInfo::default(),
        )
        .unwrap_err();
        assert!(
            status
                .message()
                .contains("task LOG-1 has unknown status bogus")
        );

        let priority = row_to_task(
            task_row("open", "ultra"),
            Vec::new(),
            BlockingInfo::default(),
        )
        .unwrap_err();
        assert!(
            priority
                .message()
                .contains("task LOG-1 has unknown priority ultra")
        );
    }
}
