use schemars::JsonSchema;

use serde::Serialize;
use serde_json::json;
use std::{
    collections::{BTreeMap, HashSet},
    str::FromStr,
};

use crate::ids::{ProjectId, TaskKey};
use crate::{AppError, ReadScope, Result, Sql, validate_limit, validate_offset};

use super::filters::TaskFilters;
use super::model::{ChildrenCounts, EpicSummary, Status, Task, TaskList, TaskListEntry, TaskStats};
use super::resolve::resolve_task_id_scoped;
use super::search::SearchQuery;
use super::sql::{count_children_by_epic, list_tasks_unchecked, task_by_key};

fn entry_id(item: &TaskListEntry) -> &str {
    match item {
        TaskListEntry::Full(task) => task.id.as_str(),
        TaskListEntry::Projected(view) => view.id.as_str(),
    }
}

async fn count_status_rows(
    conn: &mut sqlx::SqliteConnection,
    project_id: Option<&str>,
    is_epic: bool,
    scope: &ReadScope,
) -> Result<BTreeMap<Status, i64>> {
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT status, COUNT(*) FROM tasks WHERE is_epic = ",
    );
    qb.push_bind(i64::from(is_epic));
    qb.push(" AND deleted_at IS NULL");
    if let Some(project) = project_id {
        qb.push(" AND project_id = ").push_bind(project);
    }
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::ProjectId);
    qb.push(" GROUP BY status");
    let rows: Vec<(String, i64)> = qb.build_query_as().fetch_all(&mut *conn).await?;
    let mut counts: BTreeMap<Status, i64> = Status::ALL.iter().map(|status| (*status, 0)).collect();
    for (status, count) in rows {
        let status = Status::parse_db(&status, "task status statistics")?;
        counts.insert(status, count);
    }
    Ok(counts)
}

pub async fn count_by_status(
    mut sql: impl Sql,
    scope: &ReadScope,
    project_id: Option<&str>,
    is_epic: bool,
) -> Result<BTreeMap<Status, i64>> {
    let mut conn = sql.conn().await?;
    count_status_rows(&mut conn, project_id, is_epic, scope).await
}

pub async fn count_tasks_by_status(
    mut sql: impl Sql,
    scope: &ReadScope,
) -> Result<BTreeMap<Status, i64>> {
    let mut conn = sql.conn().await?;
    count_status_rows(&mut conn, None, false, scope).await
}

async fn list_epics_for_stats(
    mut sql: impl Sql,
    children: &BTreeMap<TaskKey, ChildrenCounts>,
    scope: &ReadScope,
) -> Result<Vec<EpicSummary>> {
    let mut conn = sql.conn().await?;
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT (SELECT key FROM task_keys WHERE task_id = tasks.id) AS task_key, project_id, title, status FROM tasks WHERE is_epic = 1 AND deleted_at IS NULL",
    );
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::ProjectId);
    qb.push(" ORDER BY number ASC");
    let rows: Vec<(String, String, String, String)> =
        qb.build_query_as().fetch_all(&mut *conn).await?;
    rows.into_iter()
        .map(|(key, project_id, title, status)| {
            let id = TaskKey::parse(&key)?;
            let status = Status::parse_db(&status, &format!("task {id}"))?;
            Ok(EpicSummary {
                id: id.clone(),
                project_id: ProjectId::from(project_id),
                title,
                status,
                children_counts: children.get(&id).cloned().unwrap_or_default(),
            })
        })
        .collect()
}

pub async fn task_stats(mut sql: impl Sql, scope: &ReadScope) -> Result<TaskStats> {
    let mut conn = sql.conn().await?;
    let tasks = count_status_rows(&mut conn, None, false, scope).await?;
    let children = count_children_by_epic(&mut *conn).await?;
    let epics = list_epics_for_stats(&mut *conn, &children, scope).await?;
    Ok(TaskStats { tasks, epics })
}

pub async fn task_options(
    mut sql: impl Sql,
    scope: &ReadScope,
    project_id: Option<&str>,
    query: Option<&str>,
    limit: Option<i64>,
) -> Result<TaskList> {
    let mut conn = sql.conn().await?;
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
        let page = list_tasks_unchecked(&mut *conn, &filters, limit, offset, scope).await?;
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
    mut sql: impl Sql,
    scope: &ReadScope,
    task_id: &TaskKey,
    field: Option<&str>,
    limit: Option<i64>,
) -> Result<RevisionsPage> {
    let mut conn = sql.conn().await?;
    let key = resolve_task_id_scoped(&mut *conn, scope, task_id).await?;
    let rows: Vec<(i64, String, String, Option<String>, String, String)> = sqlx::query_as(
        "SELECT r.id, (SELECT key FROM task_keys WHERE task_id = tasks.id) AS task_id, r.field, r.ref_id, r.body, r.created_at FROM task_revisions r JOIN tasks ON tasks.id = r.task_id WHERE tasks.id = (SELECT task_id FROM task_keys WHERE key = ?) ORDER BY r.id ASC",
    )
    .bind(key.as_str())
    .fetch_all(&mut *conn)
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

pub async fn get_tasks_by_ids(
    mut sql: impl Sql,
    scope: &ReadScope,
    ids: &[String],
) -> Result<TaskMany> {
    let mut conn = sql.conn().await?;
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
        let resolved = super::resolve::lookup_task(&mut *conn, id).await?;
        match resolved {
            Some(key) => {
                let task = read_task(&mut *conn, &key).await?;
                if scope.allows(task.project_id.as_str()) {
                    items.push(task);
                } else {
                    missing.push(id.clone());
                }
            }
            None => missing.push(id.clone()),
        }
    }
    Ok(TaskMany { items, missing })
}

async fn read_task(mut sql: impl Sql, key: &TaskKey) -> Result<super::model::Task> {
    let mut conn = sql.conn().await?;
    task_by_key(&mut *conn, key.as_str())
        .await?
        .ok_or_else(|| AppError::unexpected(format!("task {key} disappeared while reading")))
}
