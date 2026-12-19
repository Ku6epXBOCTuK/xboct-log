use serde_json::{Value, json};

use crate::{
    ActivityEntity, ActivityEntry, Closed, Created, Deleted, DocumentIdRef, EntityId, FieldDelta,
    Linked, PlanIdRef, ProjectId, ReleasedLink, ScopeId, TagName, Task, TaskField, TaskKey,
    Updated,
};

pub fn strings(fields: &[&str]) -> Vec<String> {
    fields.iter().map(|field| (*field).to_string()).collect()
}

pub fn values(changes: &[FieldDelta]) -> Vec<Value> {
    changes
        .iter()
        .map(|change| serde_json::to_value(change).unwrap_or(Value::Null))
        .collect()
}

pub fn change_fields(changes: &[FieldDelta]) -> Vec<String> {
    changes
        .iter()
        .map(|change| change.field.as_str().to_string())
        .collect()
}

pub fn task(key: TaskKey, fields: Vec<String>, changes: Vec<Value>) -> ActivityEntry {
    ActivityEntry::task(key, fields, changes)
}

pub fn task_changes(key: TaskKey, changes: &[FieldDelta]) -> ActivityEntry {
    ActivityEntry::task(key, change_fields(changes), values(changes))
}

pub fn task_field(key: &TaskKey, field: TaskField, changes: &[FieldDelta]) -> ActivityEntry {
    ActivityEntry::task(key.clone(), strings(&[field.as_str()]), values(changes))
}

pub fn link_effects(
    key: &TaskKey,
    field: TaskField,
    changes: &[FieldDelta],
    links: &[ReleasedLink],
) -> Vec<ActivityEntry> {
    let mut entries = vec![task_field(key, field, changes)];
    entries.extend(released(links));
    entries
}

pub fn entity(
    entity: ActivityEntity,
    id: EntityId,
    fields: Vec<String>,
    changes: Vec<Value>,
) -> ActivityEntry {
    ActivityEntry::new(entity, id, fields, changes)
}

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
        vec![json!({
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
        .map(|link| task_changes(link.task_id.clone(), &link.changes))
        .collect()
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

pub fn creation_changes(task: &Task) -> Vec<FieldDelta> {
    task.blocked_reason
        .as_ref()
        .map(|reason| FieldDelta {
            field: TaskField::BlockedReason,
            from: Value::Null,
            to: json!(reason),
        })
        .into_iter()
        .collect()
}

pub trait IntoEffects {
    fn effects(&self) -> Vec<ActivityEntry>;
}

impl IntoEffects for Created {
    fn effects(&self) -> Vec<ActivityEntry> {
        let mut entries = vec![task(
            self.task.id.clone(),
            creation_fields(&self.task),
            values(&creation_changes(&self.task)),
        )];
        if !self.links.is_empty() {
            let fields = self
                .links
                .iter()
                .map(|link| link.field.as_str().to_string())
                .collect();
            let values = self
                .links
                .iter()
                .map(|link| {
                    json!({
                        "field": link.field.as_str(),
                        "from": Value::Null,
                        "to": link.other_task_id.as_str(),
                    })
                })
                .collect();
            entries.push(task(self.task.id.clone(), fields, values));
        }
        for item in &self.attachments {
            entries.push(attachment(
                &self.task.id,
                &item.file_name,
                item.id.as_str(),
                true,
            ));
        }
        entries.extend(released(&self.released));
        entries
    }
}

impl IntoEffects for Updated {
    fn effects(&self) -> Vec<ActivityEntry> {
        let mut entries = vec![task_changes(self.task.id.clone(), &self.changes)];
        entries.extend(released(&self.released));
        entries.extend(epics(
            self.closed_epic.as_ref(),
            self.reopened_epic.as_ref(),
        ));
        entries
    }
}

impl IntoEffects for Closed {
    fn effects(&self) -> Vec<ActivityEntry> {
        let mut entries = vec![task_changes(self.task.id.clone(), &self.changes)];
        entries.extend(released(&self.released));
        entries.extend(epics(self.closed_epic.as_ref(), None));
        entries
    }
}

impl IntoEffects for Deleted {
    fn effects(&self) -> Vec<ActivityEntry> {
        let mut entries = vec![task(
            self.id.clone(),
            strings(&["deleted_at"]),
            values(&self.changes),
        )];
        entries.extend(released(&self.released));
        entries.extend(epics(self.closed_epic.as_ref(), None));
        entries
    }
}

impl IntoEffects for Linked {
    fn effects(&self) -> Vec<ActivityEntry> {
        let mut entries = vec![task_changes(self.task.id.clone(), &self.changes)];
        entries.extend(released(&self.released));
        entries
    }
}
