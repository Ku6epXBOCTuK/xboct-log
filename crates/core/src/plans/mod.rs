use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, Row, sqlite::SqliteRow};

use crate::{
    AppError, Db, PlanId, PlanIdRef, PlanKey, Result, Status, Tx,
    fetch::{fetch_by_id, unexpected},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PlanStatus {
    Backlog,
    Active,
    Done,
    Cancelled,
}

fn closed_status_sql() -> (String, Vec<&'static str>) {
    let statuses = Status::CLOSED.map(Status::as_str).to_vec();
    let placeholders = statuses.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    (placeholders, statuses)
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
    pub epics: i64,
    pub closed_tasks: i64,
}

pub use crate::common::PlanRef;

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct PlanWithCounts {
    #[serde(flatten)]
    pub plan: Plan,
    pub tasks_count: i64,
    pub epics_count: i64,
    pub closed_tasks_count: i64,
}

impl PlanWithCounts {
    pub fn new(plan: Plan, counts: PlanCounts) -> Self {
        Self {
            plan,
            tasks_count: counts.tasks,
            epics_count: counts.epics,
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

pub async fn get_plan_by_key(db: &Db, key: &str) -> Result<Option<Plan>> {
    fetch_by_id(
        sqlx::query(plan_row!(" WHERE pk.key = ?")).bind(key),
        db.pool(),
    )
    .await
}

pub async fn resolve_plan_id(db: &Db, id: &PlanIdRef) -> Result<PlanId> {
    crate::common::resolve_plan_id(db.pool(), id).await
}

async fn plan_by_id(db: &Db, id: &PlanId) -> Result<Option<Plan>> {
    fetch_by_id(
        sqlx::query(plan_row!(" WHERE p.id = ?")).bind(id.as_str()),
        db.pool(),
    )
    .await
}

pub async fn get_plan(db: &Db, id: &PlanId) -> Result<Option<Plan>> {
    plan_by_id(db, id).await
}

pub async fn require_plan(db: &Db, id: &PlanId) -> Result<Plan> {
    require_plan_id(db, id).await
}

async fn require_plan_id(db: &Db, id: &PlanId) -> Result<Plan> {
    plan_by_id(db, id)
        .await?
        .ok_or_else(|| AppError::not_found(format!("plan {id} not found")))
}

pub async fn list_plans(db: &Db) -> Result<Vec<Plan>> {
    let rows = sqlx::query_as::<_, Plan>(plan_row!(
        " WHERE p.deleted_at IS NULL ORDER BY p.name, p.id"
    ))
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

pub async fn list_deleted_plans(db: &Db) -> Result<Vec<Plan>> {
    let rows = sqlx::query_as::<_, Plan>(plan_row!(
        " WHERE p.deleted_at IS NOT NULL ORDER BY p.deleted_at DESC"
    ))
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

pub async fn count_plan_items(db: &Db) -> Result<BTreeMap<PlanId, PlanCounts>> {
    let (closed, statuses) = closed_status_sql();
    let sql = format!(
        "SELECT pi.plan_id,
            SUM(CASE WHEN t.is_epic = 0 THEN 1 ELSE 0 END) AS tasks,
            SUM(CASE WHEN t.is_epic = 1 THEN 1 ELSE 0 END) AS epics,
            SUM(CASE WHEN t.is_epic = 0 AND t.status IN ({closed}) THEN 1 ELSE 0 END) AS closed_tasks
         FROM plan_items pi
         JOIN tasks t ON t.id = pi.task_id
         WHERE t.deleted_at IS NULL
         GROUP BY pi.plan_id"
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for status in statuses {
        query = query.bind(status);
    }
    let rows = query.fetch_all(db.pool()).await?;
    let mut counts = BTreeMap::new();
    for row in rows {
        counts.insert(
            PlanId::parse(&row.get::<String, _>("plan_id"))?,
            PlanCounts {
                tasks: row.get("tasks"),
                epics: row.get("epics"),
                closed_tasks: row.get("closed_tasks"),
            },
        );
    }
    Ok(counts)
}

pub async fn plan_counts(db: &Db, id: &PlanId) -> Result<PlanCounts> {
    let (closed, statuses) = closed_status_sql();
    let sql = format!(
        "SELECT
            COALESCE(SUM(CASE WHEN t.is_epic = 0 THEN 1 ELSE 0 END), 0) AS tasks,
            COALESCE(SUM(CASE WHEN t.is_epic = 1 THEN 1 ELSE 0 END), 0) AS epics,
            COALESCE(SUM(CASE WHEN t.is_epic = 0 AND t.status IN ({closed}) THEN 1 ELSE 0 END), 0) AS closed_tasks
         FROM plan_items pi
         JOIN tasks t ON t.id = pi.task_id
         WHERE pi.plan_id = ? AND t.deleted_at IS NULL"
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for status in statuses {
        query = query.bind(status);
    }
    let row = query.bind(id.as_str()).fetch_one(db.pool()).await?;
    Ok(PlanCounts {
        tasks: row.get("tasks"),
        epics: row.get("epics"),
        closed_tasks: row.get("closed_tasks"),
    })
}

async fn allocate_number_tx(tx: &mut Tx) -> Result<i64> {
    let (high, used): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE((SELECT last_number FROM plan_number_high_water WHERE singleton = 1), 0),
                COALESCE((SELECT MAX(number) FROM plan_keys), 0)",
    )
    .fetch_one(&mut **tx)
    .await?;
    let next = high.max(used) + 1;
    bump_number_tx(tx, next).await?;
    Ok(next)
}

async fn bump_number_tx(tx: &mut Tx, number: i64) -> Result<()> {
    sqlx::query(
        "INSERT INTO plan_number_high_water (singleton, last_number) VALUES (1, ?)
         ON CONFLICT (singleton) DO UPDATE SET last_number = MAX(last_number, excluded.last_number)",
    )
    .bind(number)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn create_plan(
    db: &Db,
    name: &str,
    description: &str,
    status: PlanStatus,
) -> Result<Plan> {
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
    let mut tx = db.begin().await?;
    let number = allocate_number_tx(&mut tx).await?;
    let key = format!("{}-{}", PlanKey::PREFIX, number);
    sqlx::query(
        "INSERT INTO plans (id, name, description, status, created_at, updated_at, closed_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id.as_str())
    .bind(name)
    .bind(description.trim())
    .bind(status.as_str())
    .bind(&now)
    .bind(&now)
    .bind(closed_at)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO plan_keys (plan_id, key, number) VALUES (?, ?, ?)")
        .bind(id.as_str())
        .bind(&key)
        .bind(number)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    require_plan_id(db, &id).await
}

pub async fn update_plan(
    db: &Db,
    id: &PlanId,
    patch: &PlanPatch,
    expected_updated_at: Option<&str>,
) -> Result<Plan> {
    let current = require_plan_id(db, id).await?;
    if current.deleted_at.is_some() {
        return Err(AppError::not_found(format!("plan {id} not found")));
    }
    if let Some(expected) = expected_updated_at
        && expected != current.updated_at
    {
        return Err(AppError::conflict(format!(
            "plan {id} changed since {expected}"
        )));
    }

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
    let status = patch.status.unwrap_or(current.status);
    let now = crate::common::now_iso();
    let closed_at = match status {
        PlanStatus::Done => Some(current.closed_at.unwrap_or_else(|| now.clone())),
        _ => None,
    };

    let mut tx = db.begin().await?;
    let (key, number) = match &patch.key {
        Some(raw) => {
            let parsed = PlanKey::parse(raw)?;
            if parsed.as_str() != current.key {
                let taken: Option<String> = sqlx::query_scalar(
                    "SELECT plan_id FROM plan_keys WHERE key = ? AND plan_id <> ?",
                )
                .bind(parsed.as_str())
                .bind(current.id.as_str())
                .fetch_optional(&mut *tx)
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
    bump_number_tx(&mut tx, number).await?;
    sqlx::query(
        "UPDATE plans SET name = ?, description = ?, status = ?, closed_at = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(name)
    .bind(description)
    .bind(status.as_str())
    .bind(closed_at)
    .bind(&now)
    .bind(current.id.as_str())
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE plan_keys SET key = ?, number = ? WHERE plan_id = ?")
        .bind(&key)
        .bind(number)
        .bind(current.id.as_str())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    require_plan_id(db, &current.id).await
}

pub async fn delete_plan(db: &Db, id: &PlanId) -> Result<Plan> {
    let current = require_plan_id(db, id).await?;
    if current.deleted_at.is_some() {
        return Ok(current);
    }
    let now = crate::common::now_iso();
    sqlx::query("UPDATE plans SET deleted_at = ?, updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(&now)
        .bind(id.as_str())
        .execute(db.pool())
        .await?;
    require_plan_id(db, id).await
}

pub async fn restore_plan(db: &Db, id: &PlanId) -> Result<Plan> {
    let current = require_plan_id(db, id).await?;
    if current.deleted_at.is_none() {
        return Ok(current);
    }
    let now = crate::common::now_iso();
    sqlx::query("UPDATE plans SET deleted_at = NULL, updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(id.as_str())
        .execute(db.pool())
        .await?;
    require_plan_id(db, id).await
}
#[cfg(test)]
mod tests;

pub mod items;
pub use items::*;
