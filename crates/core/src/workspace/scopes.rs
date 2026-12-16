use schemars::JsonSchema;

use std::collections::BTreeMap;

use serde::Serialize;
use sqlx::{FromRow, Row, sqlite::SqliteRow};

use crate::common::{SqliteWriteResult, Status, now_iso};
use crate::fetch::fetch_by_id;
use crate::ids::{ProjectId, ScopeId, TaskKey};
use crate::{AppError, Result, Sql};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Scope {
    pub id: ScopeId,
    pub project_id: ProjectId,
    pub name: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ScopeCounts {
    pub tasks: i64,
    pub active_tasks: i64,
    pub epics: i64,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ScopeWithCounts {
    #[serde(flatten)]
    pub scope: Scope,
    pub task_count: i64,
    pub tasks_total: i64,
    pub epics_count: i64,
}

impl ScopeWithCounts {
    pub fn new(scope: Scope, counts: ScopeCounts) -> Self {
        Self {
            scope,
            task_count: counts.active_tasks,
            tasks_total: counts.tasks,
            epics_count: counts.epics,
        }
    }
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ScopeDeleteReport {
    pub scope: Scope,
    pub task_ids: Vec<TaskKey>,
    pub epic_ids: Vec<TaskKey>,
    pub dry_run: bool,
}

#[derive(FromRow)]
struct ScopeCountRow {
    scope_id: i64,
    tasks: i64,
    active_tasks: i64,
    epics: i64,
}

#[derive(FromRow)]
struct ScopeMemberRow {
    key: String,
    is_epic: i64,
}

impl<'r> FromRow<'r, SqliteRow> for Scope {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Scope {
            id: ScopeId::new(row.get::<i64, _>("id")),
            project_id: ProjectId::new(row.get::<String, _>("project_id")),
            name: row.get("name"),
            created_at: row.get("created_at"),
        })
    }
}

async fn get_scope_unscoped(mut sql: impl Sql, id: ScopeId) -> Result<Option<Scope>> {
    let mut conn = sql.conn().await?;
    fetch_by_id(
        sqlx::query("SELECT id, project_id, name, created_at FROM scopes WHERE id = ?")
            .bind(id.get()),
        &mut *conn,
    )
    .await
}

pub async fn get_scope(
    mut sql: impl Sql,
    read_scope: &crate::ReadScope,
    id: ScopeId,
) -> Result<Option<Scope>> {
    let mut conn = sql.conn().await?;
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT id, project_id, name, created_at FROM scopes WHERE id = ",
    );
    qb.push_bind(id.get());
    read_scope.push_project_filter(&mut qb, crate::access::ProjectColumn::ProjectId);
    qb.build_query_as::<Scope>()
        .fetch_optional(&mut *conn)
        .await
        .map_err(AppError::from)
}

pub async fn list_scopes(
    mut sql: impl Sql,
    read_scope: &crate::ReadScope,
    project_id: Option<&ProjectId>,
) -> Result<Vec<Scope>> {
    let mut conn = sql.conn().await?;
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT id, project_id, name, created_at FROM scopes WHERE 1 = 1",
    );
    if let Some(project_id) = project_id {
        qb.push(" AND project_id = ")
            .push_bind(project_id.as_str())
            .push(" COLLATE NOCASE");
    }
    read_scope.push_project_filter(&mut qb, crate::access::ProjectColumn::ProjectId);
    qb.push(" ORDER BY project_id, name");
    qb.build_query_as::<Scope>()
        .fetch_all(&mut *conn)
        .await
        .map_err(AppError::from)
}

pub async fn find_scope_by_name(
    mut sql: impl Sql,
    project_id: &ProjectId,
    name: &str,
) -> Result<Option<Scope>> {
    let mut conn = sql.conn().await?;
    fetch_by_id(
        sqlx::query(
            "SELECT id, project_id, name, created_at FROM scopes
             WHERE project_id = ? AND ULOWER(name) = ULOWER(?) ORDER BY id LIMIT 1",
        )
        .bind(project_id.as_str())
        .bind(name.trim()),
        &mut *conn,
    )
    .await
}

pub async fn scoped_project_ids(
    mut sql: impl Sql,
    read_scope: &crate::ReadScope,
) -> Result<Vec<ProjectId>> {
    let mut conn = sql.conn().await?;
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT DISTINCT project_id FROM scopes WHERE 1 = 1",
    );
    read_scope.push_project_filter(&mut qb, crate::access::ProjectColumn::ProjectId);
    let rows: Vec<String> = qb.build_query_scalar().fetch_all(&mut *conn).await?;
    Ok(rows.into_iter().map(ProjectId::new).collect())
}

pub async fn count_tasks_by_scope(
    mut sql: impl Sql,
    read_scope: &crate::ReadScope,
    project_id: Option<&ProjectId>,
) -> Result<BTreeMap<i64, ScopeCounts>> {
    let mut conn = sql.conn().await?;
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT scope_id,
            SUM(CASE WHEN is_epic = 0 THEN 1 ELSE 0 END) AS tasks,
            SUM(CASE WHEN is_epic = 0 AND status IN (",
    );
    qb.push_bind(Status::Open.as_str())
        .push(", ")
        .push_bind(Status::InProgress.as_str())
        .push(", ")
        .push_bind(Status::Blocked.as_str())
        .push(
            ") THEN 1 ELSE 0 END) AS active_tasks,
            SUM(CASE WHEN is_epic = 1 THEN 1 ELSE 0 END) AS epics
         FROM tasks
         WHERE scope_id IS NOT NULL AND deleted_at IS NULL",
        );
    if let Some(project_id) = project_id {
        qb.push(" AND project_id = ")
            .push_bind(project_id.as_str())
            .push(" COLLATE NOCASE");
    }
    read_scope.push_project_filter(&mut qb, crate::access::ProjectColumn::ProjectId);
    qb.push(" GROUP BY scope_id");
    let rows: Vec<ScopeCountRow> = qb.build_query_as().fetch_all(&mut *conn).await?;
    let mut counts = BTreeMap::new();
    for row in rows {
        counts.insert(
            row.scope_id,
            ScopeCounts {
                tasks: row.tasks,
                active_tasks: row.active_tasks,
                epics: row.epics,
            },
        );
    }
    Ok(counts)
}

async fn canonical_project_id(mut sql: impl Sql, id: &ProjectId) -> Result<Option<ProjectId>> {
    let mut conn = sql.conn().await?;
    let row: Option<String> =
        sqlx::query_scalar("SELECT id FROM projects WHERE id = ? COLLATE NOCASE")
            .bind(id.as_str())
            .fetch_optional(&mut *conn)
            .await?;
    Ok(row.map(ProjectId::new))
}

pub async fn create_scope(mut sql: impl Sql, project_id: &ProjectId, name: &str) -> Result<Scope> {
    let mut conn = sql.conn().await?;
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::validation("scope name is required"));
    }
    let Some(project_id) = canonical_project_id(&mut *conn, project_id).await? else {
        return Err(AppError::not_found(format!(
            "project {project_id} not found"
        )));
    };
    let result = sqlx::query("INSERT INTO scopes (project_id, name, created_at) VALUES (?, ?, ?)")
        .bind(project_id.as_str())
        .bind(&name)
        .bind(now_iso())
        .execute(&mut *conn)
        .await
        .conflict_with(format!("scope \"{name}\" already exists"))?;

    get_scope_unscoped(&mut *conn, ScopeId::new(result.last_insert_rowid()))
        .await?
        .ok_or_else(|| AppError::unexpected(format!("scope {name} disappeared after insert")))
}

pub async fn update_scope(mut sql: impl Sql, id: ScopeId, name: Option<&str>) -> Result<Scope> {
    let mut conn = sql.conn().await?;
    let Some(current) = get_scope_unscoped(&mut *conn, id).await? else {
        return Err(AppError::not_found(format!("scope {id} not found")));
    };
    let Some(raw_name) = name else {
        return Ok(current);
    };

    let name = raw_name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::validation("scope name is required"));
    }
    sqlx::query("UPDATE scopes SET name = ? WHERE id = ?")
        .bind(&name)
        .bind(id.get())
        .execute(&mut *conn)
        .await
        .conflict_with(format!("scope \"{name}\" already exists"))?;

    get_scope_unscoped(&mut *conn, id)
        .await?
        .ok_or_else(|| AppError::unexpected(format!("scope {id} disappeared after update")))
}

async fn scope_members(
    connection: &mut sqlx::SqliteConnection,
    id: ScopeId,
) -> Result<(Vec<TaskKey>, Vec<TaskKey>)> {
    let rows: Vec<ScopeMemberRow> = sqlx::query_as(
        "SELECT (SELECT key FROM task_keys WHERE task_id = t.id) AS key, t.is_epic
         FROM tasks t JOIN task_keys tk ON tk.task_id = t.id
         WHERE t.scope_id = ? AND t.deleted_at IS NULL ORDER BY tk.key",
    )
    .bind(id.get())
    .fetch_all(&mut *connection)
    .await?;

    let mut task_ids = Vec::new();
    let mut epic_ids = Vec::new();
    for row in rows {
        let key = TaskKey::new(row.key);
        if row.is_epic == 0 {
            task_ids.push(key);
        } else {
            epic_ids.push(key);
        }
    }
    Ok((task_ids, epic_ids))
}

pub async fn preview_scope_delete(mut sql: impl Sql, id: ScopeId) -> Result<ScopeDeleteReport> {
    let mut conn = sql.conn().await?;
    let Some(scope) = get_scope_unscoped(&mut *conn, id).await? else {
        return Err(AppError::not_found(format!("scope {id} not found")));
    };
    let (task_ids, epic_ids) = scope_members(&mut conn, id).await?;
    Ok(ScopeDeleteReport {
        scope,
        task_ids,
        epic_ids,
        dry_run: true,
    })
}

pub async fn delete_scope_detailed(mut sql: impl Sql, id: ScopeId) -> Result<ScopeDeleteReport> {
    let mut conn = sql.conn().await?;
    let Some(scope) = get_scope_unscoped(&mut *conn, id).await? else {
        return Err(AppError::not_found(format!("scope {id} not found")));
    };

    let (task_ids, epic_ids) = scope_members(&mut conn, id).await?;
    sqlx::query("UPDATE tasks SET scope_id = NULL WHERE scope_id = ?")
        .bind(id.get())
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM scopes WHERE id = ?")
        .bind(id.get())
        .execute(&mut *conn)
        .await?;

    Ok(ScopeDeleteReport {
        scope,
        task_ids,
        epic_ids,
        dry_run: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_serialize_flat() {
        let scope = Scope {
            id: ScopeId::new(3),
            project_id: ProjectId::new("log"),
            name: "release".to_string(),
            created_at: "2026-01-01T00:00:00.000Z".to_string(),
        };
        let value = serde_json::to_value(ScopeWithCounts::new(
            scope,
            ScopeCounts {
                tasks: 3,
                active_tasks: 2,
                epics: 1,
            },
        ))
        .unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "id": 3,
                "project_id": "log",
                "name": "release",
                "created_at": "2026-01-01T00:00:00.000Z",
                "task_count": 2,
                "tasks_total": 3,
                "epics_count": 1
            })
        );
    }
}
