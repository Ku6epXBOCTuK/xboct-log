use crate::entities::tasks::{BatchItem, BatchOk};
use serde_json::Value;
use xboct_log_core::{
    ActivityEntity, ActivityEntry, Change, DocumentIdRef, EntityId, PlanIdRef, ProjectId,
    ReleasedLink, ScopeId, TagName, Task, TaskField, TaskKey,
};

pub fn project(id: ProjectId, fields: Vec<String>, changes: Vec<Value>) -> ActivityEntry {
    entity(
        ActivityEntity::Project,
        EntityId::Project(id),
        fields,
        changes,
    )
}

pub fn scope(id: ScopeId, fields: Vec<String>, changes: Vec<Value>) -> ActivityEntry {
    entity(ActivityEntity::Scope, EntityId::Scope(id), fields, changes)
}

pub fn tag(name: &TagName, fields: Vec<String>, changes: Vec<Value>) -> ActivityEntry {
    entity(
        ActivityEntity::Tag,
        EntityId::Tag(TagName::normalized(name.as_str())),
        fields,
        changes,
    )
}

pub fn plan(id: &PlanIdRef, fields: Vec<String>, changes: Vec<Value>) -> ActivityEntry {
    entity(
        ActivityEntity::Plan,
        EntityId::Plan(id.clone()),
        fields,
        changes,
    )
}

pub fn document(id: &DocumentIdRef, fields: Vec<String>, changes: Vec<Value>) -> ActivityEntry {
    entity(
        ActivityEntity::Document,
        EntityId::Document(id.clone()),
        fields,
        changes,
    )
}

pub fn creation_fields(task: &Task) -> Vec<String> {
    let mut fields = Vec::new();
    if task
        .description
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
    {
        fields.push("description".to_string());
    }
    if task.status.as_str() != "backlog" {
        fields.push("status".to_string());
    }
    if task.priority.as_str() != "medium" {
        fields.push("priority".to_string());
    }
    if task.is_epic {
        fields.push("is_epic".to_string());
    }
    if task.epic_id.is_some() {
        fields.push("epic_id".to_string());
    }
    if !task.blocked_by.is_empty() {
        fields.push("blocked_by".to_string());
    }
    if !task.blocks.is_empty() {
        fields.push("blocks".to_string());
    }
    if !task.relates_to.is_empty() {
        fields.push("relates_to".to_string());
    }
    if !task.duplicates.is_empty() {
        fields.push("duplicates".to_string());
    }
    if !task.duplicated_by.is_empty() {
        fields.push("duplicated_by".to_string());
    }
    if task.scope_id.is_some() {
        fields.push("scope_id".to_string());
    }
    if task.code_path.is_some() {
        fields.push("code_path".to_string());
    }
    if task.code_symbol.is_some() {
        fields.push("code_symbol".to_string());
    }
    if !task.tags.is_empty() {
        fields.push("tags".to_string());
    }
    if task.estimate.is_some() {
        fields.push("estimate".to_string());
    }
    if task.assignee.is_some() {
        fields.push("assignee".to_string());
    }
    if task.due_at.is_some() {
        fields.push("due_at".to_string());
    }
    if task.blocked_reason.is_some() {
        fields.push("blocked_reason".to_string());
    }
    fields
}

pub fn creation_changes(task: &Task) -> Vec<Change> {
    let mut changes = Vec::new();
    if let Some(reason) = &task.blocked_reason {
        changes.push(Change {
            field: TaskField::BlockedReason,
            from: Value::Null,
            to: serde_json::json!(reason),
        });
    }
    changes
}

pub fn strings(fields: &[&str]) -> Vec<String> {
    fields.iter().map(|field| (*field).to_string()).collect()
}

pub fn task(key: TaskKey, fields: Vec<String>, changes: Vec<Value>) -> ActivityEntry {
    ActivityEntry::task(key, fields, changes)
}

pub fn entity(
    entity: ActivityEntity,
    id: EntityId,
    fields: Vec<String>,
    changes: Vec<Value>,
) -> ActivityEntry {
    ActivityEntry::new(entity, id, fields, changes)
}

pub fn change_fields(changes: &[xboct_log_core::Change]) -> Vec<String> {
    changes
        .iter()
        .map(|change| change.field.as_str().to_string())
        .collect()
}

pub fn values(changes: &[xboct_log_core::Change]) -> Vec<Value> {
    changes
        .iter()
        .map(|change| serde_json::to_value(change).unwrap_or(Value::Null))
        .collect()
}

pub fn attachment(
    task_id: &TaskKey,
    file_name: &str,
    ref_id: &str,
    present: bool,
) -> ActivityEntry {
    let (from, to) = if present {
        (Value::Null, Value::from(file_name))
    } else {
        (Value::from(file_name), Value::Null)
    };
    ActivityEntry::task(
        task_id.clone(),
        strings(&["attachments"]),
        vec![serde_json::json!({
            "field": "attachments",
            "from": from,
            "to": to,
            "ref_id": ref_id,
        })],
    )
}

pub fn released(links: &[ReleasedLink]) -> Vec<ActivityEntry> {
    links
        .iter()
        .map(|link| {
            let changes = values(&link.changes);
            let fields = link
                .changes
                .iter()
                .map(|change| change.field.as_str().to_string())
                .collect::<Vec<_>>();
            ActivityEntry::task(link.task_id.clone(), fields, changes)
        })
        .collect()
}

pub fn batch_entries<F>(items: &[BatchItem], fields: F) -> Vec<ActivityEntry>
where
    F: Fn(&BatchOk) -> Vec<String>,
{
    let mut entries = Vec::new();
    for item in items {
        let BatchItem::Ok(item) = item else {
            continue;
        };
        entries.push(task(
            item.task.id.clone(),
            fields(item),
            values(&item.changes),
        ));
        for file in &item.attachments {
            entries.push(attachment(
                &item.task.id,
                &file.file_name,
                file.id.as_str(),
                true,
            ));
        }
        entries.extend(released(&item.released));
        entries.extend(epics(
            item.closed_epic.as_ref(),
            item.reopened_epic.as_ref(),
        ));
    }
    entries
}

pub fn epics(closed: Option<&Task>, reopened: Option<&Task>) -> Vec<ActivityEntry> {
    let mut entries = Vec::new();
    for epic in [closed, reopened].into_iter().flatten() {
        entries.push(ActivityEntry::task(
            epic.id.clone(),
            strings(&["status", "closed_reason"]),
            Vec::new(),
        ));
    }
    entries
}
