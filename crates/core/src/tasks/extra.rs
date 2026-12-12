use schemars::JsonSchema;

use serde::Serialize;
use serde_json::json;
use std::{
    collections::{BTreeMap, HashSet},
    str::FromStr,
};

use crate::ids::{ProjectId, TaskKey};
use crate::{AppError, Db, Result, validate_limit, validate_offset};

use super::filters::TaskFilters;
use super::model::{EpicSummary, Status, Task, TaskList, TaskListEntry, TaskStats};
use super::resolve::resolve_task_id;
use super::search::SearchQuery;
use super::sql::{list_tasks_unchecked, task_by_key};

fn entry_id(item: &TaskListEntry) -> &str {
    match item {
        TaskListEntry::Full(task) => task.id.as_str(),
        TaskListEntry::Projected(view) => view.id.as_str(),
    }
}

pub async fn count_by_status(
    db: &Db,
    project_id: Option<&str>,
    is_epic: bool,
) -> Result<BTreeMap<Status, i64>> {
    crate::common::count_by_status(db.pool(), project_id, is_epic).await
}

pub async fn count_tasks_by_status(db: &Db) -> Result<BTreeMap<Status, i64>> {
    count_by_status(db, None, false).await
}

pub async fn count_children_by_epic(db: &Db) -> Result<BTreeMap<String, BTreeMap<String, i64>>> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT (SELECT key FROM task_keys WHERE task_id = epic.id), tasks.status, COUNT(*) FROM tasks JOIN tasks epic ON epic.id = tasks.epic_id WHERE tasks.deleted_at IS NULL GROUP BY epic.id, tasks.status",
    )
    .fetch_all(db.pool())
    .await?;
    let mut counts: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    for (epic, status, count) in rows {
        let entry = counts.entry(epic).or_insert_with(|| {
            let mut empty = BTreeMap::new();
            for status in Status::ALL {
                let name = serde_json::to_value(status)
                    .ok()
                    .and_then(|value| value.as_str().map(str::to_owned))
                    .unwrap_or_default();
                empty.insert(name, 0);
            }
            empty.insert("total".to_string(), 0);
            empty
        });
        entry.insert(status, count);
        *entry.entry("total".to_string()).or_insert(0) += count;
    }
    Ok(counts)
}

async fn list_epics_for_stats(db: &Db) -> Result<Vec<EpicSummary>> {
    let rows: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT (SELECT key FROM task_keys WHERE task_id = tasks.id) AS task_key, project_id, title, status FROM tasks WHERE is_epic = 1 AND deleted_at IS NULL ORDER BY number ASC",
    )
    .fetch_all(db.pool())
    .await?;
    rows.into_iter()
        .map(|(key, project_id, title, status)| {
            let status = Status::parse_db(&status, &format!("task {key}"))?;
            Ok(EpicSummary {
                id: TaskKey::from(key),
                project_id: ProjectId::from(project_id),
                title,
                status,
                children_counts: None,
            })
        })
        .collect()
}

pub async fn task_stats(db: &Db) -> Result<TaskStats> {
    let tasks = count_tasks_by_status(db).await?;
    let children = count_children_by_epic(db).await?;
    let mut epics = list_epics_for_stats(db).await?;
    for epic in &mut epics {
        epic.children_counts = children.get(epic.id.as_str()).cloned();
    }
    Ok(TaskStats { tasks, epics })
}

pub async fn task_options(
    db: &Db,
    project_id: Option<&str>,
    query: Option<&str>,
    limit: Option<i64>,
) -> Result<TaskList> {
    let parsed = query.map(SearchQuery::from_str).transpose()?;
    let (text, numbers, ids) = match &parsed {
        Some(query) => (
            query.text_terms().map(str::to_owned).collect::<Vec<_>>(),
            query.numbers(),
            query.ids(),
        ),
        None => (Vec::new(), Vec::new(), Vec::new()),
    };
    let default = if text.is_empty() && numbers.is_empty() && ids.is_empty() {
        5000
    } else {
        50
    };
    let limit = validate_limit(limit, default, 5000)?;
    let offset = validate_offset(None)?;
    let mut input = json!({
        "include_description": false,
        "sort": "number",
        "order": "asc",
        "limit": limit.get()
    });
    if let Some(project_id) = project_id {
        input["project_id"] = json!(project_id);
    }

    let mut inputs = Vec::new();
    if text.is_empty() && numbers.is_empty() && ids.is_empty() {
        inputs.push(input);
    } else {
        if !text.is_empty() {
            let mut text_input = input.clone();
            text_input["q"] = json!(text.join(" "));
            inputs.push(text_input);
        }
        if !numbers.is_empty() || !ids.is_empty() {
            let mut exact_input = input;
            if !numbers.is_empty() {
                exact_input["number_exact"] = json!(numbers);
            }
            if !ids.is_empty() {
                exact_input["id_exact"] = json!(ids);
            }
            inputs.push(exact_input);
        }
    }

    let mut total = 0;
    let mut matched = Vec::new();
    for value in inputs {
        let filters: TaskFilters = serde_json::from_value(value)?;
        filters.validate()?;
        let page = list_tasks_unchecked(db, &filters, limit, offset).await?;
        total += page.total;
        matched.extend(page.items);
    }

    let mut seen = HashSet::new();
    let mut duplicates = 0;
    let mut items = Vec::new();
    for item in matched {
        if seen.insert(entry_id(&item).to_owned()) {
            items.push(item);
        } else {
            duplicates += 1;
        }
    }
    total -= duplicates;
    let items: Vec<TaskListEntry> = items
        .into_iter()
        .take(usize::try_from(limit.get()).unwrap_or(usize::MAX))
        .collect();
    let size = items.len();
    let next = offset
        .get()
        .saturating_add(i64::try_from(size).unwrap_or(i64::MAX));
    Ok(TaskList {
        items,
        total,
        offset: offset.get(),
        size,
        page_size: limit.get(),
        next_offset: (total > next).then_some(next),
    })
}

pub fn revision_item(
    row: &(i64, String, String, Option<String>, String, String),
) -> Result<Revision> {
    Ok(Revision {
        id: row.0,
        task_id: TaskKey::from(row.1.clone()),
        field: row.2.clone(),
        ref_id: row.3.as_deref().map(crate::CommentId::parse).transpose()?,
        body: row.4.clone(),
        created_at: row.5.clone(),
    })
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Revision {
    pub id: i64,
    pub task_id: TaskKey,
    pub field: String,
    pub ref_id: Option<crate::CommentId>,
    pub body: String,
    pub created_at: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RevisionsPage {
    pub items: Vec<Revision>,
    pub total: i64,
}

pub async fn list_revisions(
    db: &Db,
    task_id: &TaskKey,
    field: Option<&str>,
    limit: Option<i64>,
) -> Result<RevisionsPage> {
    let key = resolve_task_id(db, task_id).await?;
    let rows: Vec<(i64, String, String, Option<String>, String, String)> = sqlx::query_as(
        "SELECT r.id, (SELECT key FROM task_keys WHERE task_id = tasks.id) AS task_id, r.field, r.ref_id, r.body, r.created_at FROM task_revisions r JOIN tasks ON tasks.id = r.task_id WHERE tasks.id = (SELECT task_id FROM task_keys WHERE key = ?) ORDER BY r.id ASC",
    )
    .bind(key.as_str())
    .fetch_all(db.pool())
    .await?;
    let limit = validate_limit(limit, 50, 200)?.get() as usize;
    let items: Vec<Revision> = rows
        .iter()
        .filter(|row| field.is_none_or(|wanted| row.2 == wanted))
        .take(limit)
        .map(revision_item)
        .collect::<Result<Vec<_>>>()?;
    let total = items.len() as i64;
    Ok(RevisionsPage { items, total })
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TaskMany {
    pub items: Vec<Task>,
    pub missing: Vec<String>,
}

pub async fn get_tasks_by_ids(db: &Db, ids: &[String]) -> Result<TaskMany> {
    if ids.is_empty() {
        return Err(AppError::validation("task_ids needs at least one id"));
    }
    if ids.len() > 100 {
        return Err(AppError::validation("task_ids takes at most 100 ids"));
    }
    let mut seen: Vec<String> = Vec::new();
    let mut items = Vec::new();
    let mut missing = Vec::new();
    for id in ids {
        if seen.contains(id) {
            continue;
        }
        seen.push(id.clone());
        let resolved = super::resolve::lookup_task(db, id).await?;
        match resolved {
            Some(key) => {
                let task = read_task(db, &key).await?;
                items.push(task);
            }
            None => missing.push(id.clone()),
        }
    }
    Ok(TaskMany { items, missing })
}

async fn read_task(db: &Db, key: &TaskKey) -> Result<super::model::Task> {
    task_by_key(db, key.as_str())
        .await?
        .ok_or_else(|| AppError::unexpected(format!("task {key} disappeared while reading")))
}
