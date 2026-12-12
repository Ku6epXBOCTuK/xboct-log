use crate::{AppError, PlanId, PlanIdRef, Result, Sql};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
pub struct PlanRef {
    pub id: PlanId,
    pub name: String,
}

pub async fn resolve_plan_id(mut sql: impl Sql, id: &PlanIdRef) -> Result<PlanId> {
    let mut conn = sql.conn().await?;
    match id {
        PlanIdRef::Uuid(id) => Ok(id.clone()),
        PlanIdRef::Key(key) => {
            let raw: String = sqlx::query_scalar(
                "SELECT p.id FROM plans p JOIN plan_keys pk ON pk.plan_id = p.id WHERE pk.key = ?",
            )
            .bind(key.as_str())
            .fetch_optional(&mut *conn)
            .await?
            .ok_or_else(|| AppError::not_found(format!("plan {key} not found")))?;
            PlanId::parse(&raw)
        }
    }
}
