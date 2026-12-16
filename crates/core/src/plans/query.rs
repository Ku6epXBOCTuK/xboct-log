use schemars::JsonSchema;
use serde::Deserialize;
use sqlx::{FromRow, QueryBuilder, Row, Sqlite, sqlite::SqliteRow};

use crate::{
    PlanCounts, PlanIdRef, PlanOrder, PlanStatus, PlanWithCounts, Result, Sql, Status, TaskList,
    TaskListEntry, get_task,
    query::{OneOrList, push_in_text, push_like},
    require_plan, resolve_plan_id, validate_limit, validate_offset,
};

use super::Plan;

#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PlanQuery {
    #[schemars(
        description = "Include soft-deleted plans alongside active ones. By default they are hidden."
    )]
    pub include_deleted: Option<bool>,
    #[schemars(description = "Return only soft-deleted plans. Overrides include_deleted.")]
    pub deleted_only: Option<bool>,
    #[schemars(
        description = "Return only plans with these statuses. Accepts one status or a list."
    )]
    pub status: Option<OneOrList<PlanStatus>>,
    #[schemars(
        description = "Keep only plans whose name or short key contains this text, case-insensitively (e.g. q='roadmap', q='PL-1')."
    )]
    pub q: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanItemsQuery {
    #[schemars(description = "Plan id: short key 'PL-1' (case-insensitive) or the full UUID.")]
    pub plan_id: PlanIdRef,
    #[serde(default)]
    #[schemars(
        description = "Return only unfinished tasks. Epics are hidden unless include_epics is true. Defaults to true."
    )]
    pub unfinished: Option<bool>,
    #[serde(default)]
    #[schemars(description = "Include epics in the result. Defaults to false.")]
    pub include_epics: Option<bool>,
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(default)]
    pub offset: Option<u32>,
}

struct PlanQueryRow {
    plan: Plan,
    counts: PlanCounts,
}

impl<'r> FromRow<'r, SqliteRow> for PlanQueryRow {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            plan: Plan::from_row(row)?,
            counts: PlanCounts {
                tasks: row.get("tasks"),
                closed_tasks: row.get("closed_tasks"),
            },
        })
    }
}

pub(super) fn push_counts(qb: &mut QueryBuilder<Sqlite>) {
    qb.push("COALESCE(SUM(CASE WHEN t.is_epic = 0 THEN 1 ELSE 0 END), 0) AS tasks, ")
        .push("COALESCE(SUM(CASE WHEN t.is_epic = 0 AND t.status IN (")
        .push_bind(Status::Done.as_str())
        .push(", ")
        .push_bind(Status::Cancelled.as_str())
        .push(") THEN 1 ELSE 0 END), 0) AS closed_tasks");
}

pub async fn query_plans(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    query: &PlanQuery,
) -> Result<Vec<PlanWithCounts>> {
    let mut conn = sql.conn().await?;
    let term = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|term| !term.is_empty());

    let mut qb = QueryBuilder::<Sqlite>::new(
        "SELECT p.id, COALESCE(pk.key, 'PL-0') AS key, COALESCE(pk.number, 0) AS number,
         p.name, p.description, p.status, p.created_at, p.updated_at, p.closed_at, p.deleted_at,
         COALESCE(c.tasks, 0) AS tasks, COALESCE(c.closed_tasks, 0) AS closed_tasks
         FROM plans p LEFT JOIN plan_keys pk ON pk.plan_id = p.id
         LEFT JOIN (SELECT pm.plan_id, ",
    );
    push_counts(&mut qb);
    qb.push(
        " FROM plan_members pm JOIN tasks t ON t.id = pm.task_id
         WHERE t.deleted_at IS NULL",
    );
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    qb.push(" GROUP BY pm.plan_id) c ON c.plan_id = p.id WHERE 1 = 1");
    if !scope.is_all() {
        if scope.is_empty() {
            qb.push(" AND 0");
        } else {
            qb.push(
                " AND EXISTS (SELECT 1 FROM plan_members pmv JOIN tasks tv ON tv.id = pmv.task_id
                 WHERE pmv.plan_id = p.id AND tv.deleted_at IS NULL",
            );
            scope.push_project_filter(&mut qb, crate::access::ProjectColumn::PlanVisibleTask);
            qb.push(")");
        }
    }
    if let Some(statuses) = &query.status {
        let values: Vec<&str> = statuses
            .clone()
            .into_vec()
            .iter()
            .map(|status| status.as_str())
            .collect();
        qb.push(" AND ");
        push_in_text(&mut qb, "p.status", &values);
    }
    if let Some(term) = term {
        qb.push(" AND (");
        push_like(&mut qb, "ULOWER(p.name)", term);
        qb.push(" OR ");
        push_like(&mut qb, "ULOWER(COALESCE(pk.key, ''))", term);
        qb.push(")");
    }
    if query.deleted_only == Some(true) {
        qb.push(" AND p.deleted_at IS NOT NULL");
    } else if query.include_deleted != Some(true) {
        qb.push(" AND p.deleted_at IS NULL");
    }
    qb.push(" ORDER BY p.name, p.id");

    let rows: Vec<PlanQueryRow> = qb.build_query_as().fetch_all(&mut *conn).await?;
    Ok(rows
        .into_iter()
        .map(|row| PlanWithCounts::new(row.plan, row.counts))
        .collect())
}

pub async fn query_plan_items(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    query: &PlanItemsQuery,
) -> Result<TaskList> {
    let mut conn = sql.conn().await?;
    let plan_id = resolve_plan_id(&mut *conn, &query.plan_id).await?;
    require_plan(&mut *conn, scope, &plan_id).await?;
    let order = PlanOrder::load(&mut *conn, &plan_id).await?;
    let mut tasks = Vec::new();
    for key in order.keys() {
        let task = get_task(&mut *conn, scope, key.as_str()).await?;
        if (task.is_epic && query.include_epics != Some(true))
            || (query.unfinished != Some(false) && task.status.is_closed())
        {
            continue;
        }
        tasks.push(TaskListEntry::Full(task));
    }
    let total = tasks.len() as i64;
    let limit = validate_limit(query.limit.map(i64::from), 100, 1000)?.get();
    let offset = validate_offset(query.offset.map(i64::from))?.get();
    let page = tasks
        .into_iter()
        .skip(offset as usize)
        .take(limit as usize)
        .collect::<Vec<_>>();
    let size = page.len();
    let next_offset = if offset + (size as i64) < total {
        Some(offset + size as i64)
    } else {
        None
    };
    Ok(TaskList {
        items: page,
        total,
        offset,
        size,
        page_size: limit,
        next_offset,
    })
}
