use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, Row, Sqlite, sqlite::SqliteRow};

use crate::{
    AppError, Overlay, PlanId, PlanIdRef, PlanKey, Result, Sql,
    common::{NumberSequence, allocate_number_tx, bump_number_tx},
    error::stale_version,
    fetch::{fetch_by_id, unexpected},
    linkify_stable_refs, require_version,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PlanStatus {
    Backlog,
    Active,
    Done,
    Cancelled,
}

impl PlanStatus {
    pub const ALL: [Self; 4] = [Self::Backlog, Self::Active, Self::Done, Self::Cancelled];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Active => "active",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Plan {
    pub id: PlanId,
    pub key: String,
    pub number: i64,
    pub name: String,
    pub description: String,
    pub status: PlanStatus,
    pub created_at: String,
    pub updated_at: String,
    pub closed_at: Option<String>,
    pub deleted_at: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct PlanCounts {
    pub tasks: i64,
    pub closed_tasks: i64,
}

#[derive(FromRow)]
struct PlanCountsRow {
    tasks: i64,
    closed_tasks: i64,
}

pub use crate::common::PlanRef;

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct PlanWithCounts {
    #[serde(flatten)]
    pub plan: Plan,
    pub tasks_count: i64,
    pub closed_tasks_count: i64,
}

impl PlanWithCounts {
    pub fn new(plan: Plan, counts: PlanCounts) -> Self {
        Self {
            plan,
            tasks_count: counts.tasks,
            closed_tasks_count: counts.closed_tasks,
        }
    }
}

#[derive(Debug, Default, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanPatch {
    #[serde(default)]
    #[schemars(description = "Short plan id in 'PL-NUMBER' form, e.g. 'PL-1'. Must be unique.")]
    pub key: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub status: Option<PlanStatus>,
}

impl Overlay for PlanPatch {
    fn overlay(self, top: Self) -> Self {
        Self {
            key: top.key.or(self.key),
            name: top.name.or(self.name),
            description: top.description.or(self.description),
            status: top.status.or(self.status),
        }
    }
}

impl<'r> FromRow<'r, SqliteRow> for Plan {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        let status: String = row.get("status");
        let id: String = row.get("id");
        Ok(Plan {
            id: PlanId::parse(&id).map_err(|error| unexpected(error.message()))?,
            key: row.get("key"),
            number: row.get("number"),
            name: row.get("name"),
            description: row.get("description"),
            status: PlanStatus::from_db(&status).ok_or_else(|| {
                unexpected(format!(
                    "plan {} has unknown status {status}",
                    row.get::<String, _>("id")
                ))
            })?,
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
            closed_at: row.get("closed_at"),
            deleted_at: row.get("deleted_at"),
        })
    }
}

macro_rules! plan_row {
    ($($tail:literal)*) => {
        concat!(
            "SELECT p.id, COALESCE(pk.key, 'PL-0') AS key, COALESCE(pk.number, 0) AS number, ",
            "p.name, p.description, p.status, p.created_at, p.updated_at, p.closed_at, p.deleted_at ",
            "FROM plans p LEFT JOIN plan_keys pk ON pk.plan_id = p.id",
            $($tail)*
        )
    };
}

pub async fn get_plan_by_key(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    key: &str,
) -> Result<Option<Plan>> {
    let mut conn = sql.conn().await?;
    let plan: Option<Plan> = fetch_by_id(
        sqlx::query(plan_row!(" WHERE pk.key = ?")).bind(key),
        &mut *conn,
    )
    .await?;
    if let Some(plan) = &plan
        && !plan_visible(&mut conn, scope, &plan.id).await?
    {
        return Ok(None);
    }
    Ok(plan)
}

pub async fn resolve_plan_id(mut sql: impl Sql, id: &PlanIdRef) -> Result<PlanId> {
    let mut conn = sql.conn().await?;
    crate::common::resolve_plan_id(&mut *conn, id).await
}

async fn plan_visible(
    conn: &mut sqlx::SqliteConnection,
    scope: &crate::ReadScope,
    id: &PlanId,
) -> Result<bool> {
    if scope.is_all() {
        return Ok(true);
    }
    if scope.is_empty() {
        return Ok(false);
    }
    let mut qb = QueryBuilder::<Sqlite>::new("SELECT 1 FROM plans p WHERE p.id = ");
    qb.push_bind(id.as_str());
    qb.push(
        " AND EXISTS (SELECT 1 FROM plan_members pm JOIN tasks t ON t.id = pm.task_id
                      WHERE pm.plan_id = p.id AND t.deleted_at IS NULL",
    );
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    qb.push(")");
    let found: Option<i64> = qb.build_query_scalar().fetch_optional(&mut *conn).await?;
    Ok(found.is_some())
}

async fn plan_by_id<'e, E>(executor: E, id: &PlanId) -> Result<Option<Plan>>
where
    E: sqlx::Executor<'e, Database = sqlx::Sqlite>,
{
    fetch_by_id(
        sqlx::query(plan_row!(" WHERE p.id = ?")).bind(id.as_str()),
        executor,
    )
    .await
}

pub async fn get_plan(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    id: &PlanId,
) -> Result<Option<Plan>> {
    let mut conn = sql.conn().await?;
    let plan = plan_by_id(&mut *conn, id).await?;
    if let Some(plan) = &plan
        && !plan_visible(&mut conn, scope, &plan.id).await?
    {
        return Ok(None);
    }
    Ok(plan)
}

pub async fn require_plan(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    id: &PlanId,
) -> Result<Plan> {
    let mut conn = sql.conn().await?;
    let plan = require_plan_id(&mut *conn, id).await?;
    if !plan_visible(&mut conn, scope, &plan.id).await? {
        return Err(AppError::not_found(format!("plan {id} not found")));
    }
    Ok(plan)
}

pub(crate) async fn require_plan_unscoped(mut sql: impl Sql, id: &PlanId) -> Result<Plan> {
    let mut conn = sql.conn().await?;
    require_plan_id(&mut *conn, id).await
}

async fn require_plan_id(mut sql: impl Sql, id: &PlanId) -> Result<Plan> {
    let mut conn = sql.conn().await?;
    plan_by_id(&mut *conn, id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("plan {id} not found")))
}

pub async fn plan_counts(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    id: &PlanId,
) -> Result<PlanCounts> {
    let mut conn = sql.conn().await?;
    let mut qb = QueryBuilder::<Sqlite>::new("SELECT ");
    query::push_counts(&mut qb);
    qb.push(
        " FROM plan_members pm JOIN tasks t ON t.id = pm.task_id
         WHERE pm.plan_id = ",
    )
    .push_bind(id.as_str())
    .push(" AND t.deleted_at IS NULL");
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::TaskAlias);
    let row: PlanCountsRow = qb.build_query_as().fetch_one(&mut *conn).await?;
    Ok(PlanCounts {
        tasks: row.tasks,
        closed_tasks: row.closed_tasks,
    })
}

pub async fn create_plan(
    mut sql: impl Sql,
    name: &str,
    description: &str,
    status: PlanStatus,
) -> Result<Plan> {
    let mut conn = sql.conn().await?;
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::validation("plan name is required"));
    }
    let id = PlanId::generate();
    let now = crate::common::now_iso();
    let closed_at = if status == PlanStatus::Done {
        Some(now.clone())
    } else {
        None
    };
    let description = linkify_stable_refs(&mut *conn, description.trim()).await?;
    let number = allocate_number_tx(&mut *conn, NumberSequence::Plan).await?;
    let key = format!("{}-{}", PlanKey::PREFIX, number);
    sqlx::query(
        "INSERT INTO plans (id, name, description, status, created_at, updated_at, closed_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id.as_str())
    .bind(name)
    .bind(&description)
    .bind(status.as_str())
    .bind(&now)
    .bind(&now)
    .bind(closed_at)
    .execute(&mut *conn)
    .await?;
    sqlx::query("INSERT INTO plan_keys (plan_id, key, number) VALUES (?, ?, ?)")
        .bind(id.as_str())
        .bind(&key)
        .bind(number)
        .execute(&mut *conn)
        .await?;
    require_plan_id(&mut *conn, &id).await
}

pub async fn update_plan(
    mut sql: impl Sql,
    id: &PlanId,
    patch: &PlanPatch,
    expected_updated_at: Option<&str>,
) -> Result<Plan> {
    let mut conn = sql.conn().await?;
    let current = plan_by_id(&mut *conn, id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("plan {id} not found")))?;
    if current.deleted_at.is_some() {
        return Err(AppError::not_found(format!("plan {id} not found")));
    }
    require_version(
        &format!("plan {id}"),
        &current.updated_at,
        expected_updated_at,
    )?;

    let name = match &patch.name {
        Some(raw) => {
            let name = raw.trim();
            if name.is_empty() {
                return Err(AppError::validation("plan name is required"));
            }
            name.to_string()
        }
        None => current.name.clone(),
    };
    let description = match &patch.description {
        Some(raw) => raw.trim().to_string(),
        None => current.description.clone(),
    };
    let description = linkify_stable_refs(&mut *conn, &description).await?;
    let status = patch.status.unwrap_or(current.status);
    let now = crate::common::monotonic_now_iso(&current.updated_at);
    let closed_at = match status {
        PlanStatus::Done => Some(current.closed_at.unwrap_or_else(|| now.clone())),
        _ => None,
    };

    let (key, number) = match &patch.key {
        Some(raw) => {
            let parsed = PlanKey::parse(raw)?;
            if parsed.as_str() != current.key {
                let taken: Option<String> = sqlx::query_scalar(
                    "SELECT plan_id FROM plan_keys WHERE key = ? AND plan_id <> ?",
                )
                .bind(parsed.as_str())
                .bind(current.id.as_str())
                .fetch_optional(&mut *conn)
                .await?;
                if taken.is_some() {
                    return Err(AppError::conflict(format!(
                        "plan key {} already in use",
                        parsed.as_str()
                    )));
                }
            }
            let number = parsed.number()?;
            (parsed.into_string(), number)
        }
        None => (current.key.clone(), current.number),
    };
    let written = sqlx::query(
        "UPDATE plans SET name = ?, description = ?, status = ?, closed_at = ?, updated_at = ?
         WHERE id = ? AND (? IS NULL OR updated_at = ?)",
    )
    .bind(name)
    .bind(description)
    .bind(status.as_str())
    .bind(closed_at)
    .bind(&now)
    .bind(current.id.as_str())
    .bind(expected_updated_at)
    .bind(expected_updated_at)
    .execute(&mut *conn)
    .await?;
    if let Some(expected) = expected_updated_at
        && written.rows_affected() == 0
    {
        return Err(stale_version(&format!("plan {id}"), expected));
    }
    bump_number_tx(&mut *conn, NumberSequence::Plan, number).await?;
    sqlx::query("UPDATE plan_keys SET key = ?, number = ? WHERE plan_id = ?")
        .bind(&key)
        .bind(number)
        .bind(current.id.as_str())
        .execute(&mut *conn)
        .await?;
    require_plan_id(&mut *conn, &current.id).await
}

pub async fn delete_plan(mut sql: impl Sql, id: &PlanId) -> Result<Plan> {
    let mut conn = sql.conn().await?;
    let current = require_plan_id(&mut *conn, id).await?;
    if current.deleted_at.is_some() {
        return Ok(current);
    }
    let now = crate::common::now_iso();
    sqlx::query("UPDATE plans SET deleted_at = ?, updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(&now)
        .bind(id.as_str())
        .execute(&mut *conn)
        .await?;
    require_plan_id(&mut *conn, id).await
}

pub async fn restore_plan(mut sql: impl Sql, id: &PlanId) -> Result<Plan> {
    let mut conn = sql.conn().await?;
    let current = require_plan_id(&mut *conn, id).await?;
    if current.deleted_at.is_none() {
        return Ok(current);
    }
    let now = crate::common::now_iso();
    sqlx::query("UPDATE plans SET deleted_at = NULL, updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(id.as_str())
        .execute(&mut *conn)
        .await?;
    require_plan_id(&mut *conn, id).await
}
#[cfg(test)]
mod tests;

pub mod items;
pub use items::*;

pub mod projection;
pub use projection::*;

pub mod query;
pub use query::*;
