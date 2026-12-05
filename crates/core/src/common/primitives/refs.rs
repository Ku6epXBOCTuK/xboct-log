use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::{AppError, PlanId, PlanIdRef, Result};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
pub struct PlanRef {
    pub id: PlanId,
    pub name: String,
}

pub async fn resolve_plan_id(pool: &SqlitePool, id: &PlanIdRef) -> Result<PlanId> {
    match id {
        PlanIdRef::Uuid(id) => Ok(id.clone()),
        PlanIdRef::Key(key) => {
            let raw: String = sqlx::query_scalar(
                "SELECT p.id FROM plans p JOIN plan_keys pk ON pk.plan_id = p.id WHERE pk.key = ?",
            )
            .bind(key.as_str())
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::not_found(format!("plan {key} not found")))?;
            PlanId::parse(&raw)
        }
    }
}
