use std::fmt;

use crate::common::stable_refs::StableRef;
use crate::ids::{ProjectId, ScopeId, TaskKey, fold_task_key_case, parse_reference_number};
use crate::{AppError, MissingEntity, PatchField, Result, Sql, find_scope_by_name};

struct EpicRef<'a>(&'a str);

impl fmt::Display for EpicRef<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl MissingEntity for EpicRef<'_> {
    const ENTITY: &'static str = "epic";
}

fn is_bare_number(value: &str) -> bool {
    !value.is_empty() && value.chars().all(|character| character.is_ascii_digit())
}

async fn project_prefix(mut sql: impl Sql, prefix: &str) -> Result<Option<(String, String)>> {
    let mut conn = sql.conn().await?;
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT id, prefix FROM projects WHERE id = ? OR prefix = ? COLLATE NOCASE LIMIT 1",
    )
    .bind(prefix)
    .bind(prefix)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row)
}

async fn near_task_keys(mut sql: impl Sql, project_id: &str, number: i64) -> Result<Vec<String>> {
    let mut conn = sql.conn().await?;
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT keys.key FROM tasks t JOIN task_keys keys ON keys.task_id = t.id
         WHERE t.project_id = ? AND t.number BETWEEN ? AND ? AND t.deleted_at IS NULL
         ORDER BY ABS(t.number - ?) LIMIT 3",
    )
    .bind(project_id)
    .bind(number.saturating_sub(3))
    .bind(number.saturating_add(3))
    .bind(number)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|(key,)| key).collect())
}

async fn moved_task_hint(mut sql: impl Sql, id: &str) -> Result<Option<String>> {
    let mut conn = sql.conn().await?;
    let row: Option<(String, String, i64)> = sqlx::query_as(
        "SELECT (SELECT key FROM task_keys WHERE task_id = tasks.id), tasks.project_id, tasks.deleted_at IS NOT NULL
         FROM task_move_history history
         JOIN tasks ON tasks.id = history.task_id
         WHERE (history.old_key = ? OR history.old_key = ?) LIMIT 1",
    )
    .bind(id)
    .bind(fold_task_key_case(id))
    .fetch_optional(&mut *conn)
    .await?;
    let Some((key, project_id, deleted)) = row else {
        return Ok(None);
    };
    let suffix = if deleted == 1 {
        " (task is deleted)"
    } else {
        ""
    };
    Ok(Some(format!(
        "moved to {key} in project {project_id}{suffix}"
    )))
}

async fn hint_for_full_id(mut sql: impl Sql, id: &str) -> Result<Option<String>> {
    let mut conn = sql.conn().await?;
    if let Some(hint) = moved_task_hint(&mut *conn, id).await? {
        return Ok(Some(hint));
    }
    let Some((prefix, number)) = id.rsplit_once('-') else {
        return Ok(None);
    };
    if !is_bare_number(number) {
        return Ok(None);
    }
    let Some(number) = parse_reference_number(number) else {
        return Ok(None);
    };
    let Some((project_id, _)) = project_prefix(&mut *conn, prefix).await? else {
        let rows: Vec<(String,)> = sqlx::query_as("SELECT prefix FROM projects ORDER BY prefix")
            .fetch_all(&mut *conn)
            .await?;
        if rows.is_empty() {
            return Ok(None);
        }
        let known: Vec<String> = rows.into_iter().map(|(prefix,)| prefix).collect();
        return Ok(Some(format!(
            "unknown project prefix '{prefix}' (known: {})",
            known.join(", ")
        )));
    };
    let keys = near_task_keys(&mut *conn, &project_id, number.get()).await?;
    if keys.is_empty() {
        return Ok(None);
    }
    Ok(Some(format!("did you mean {}?", keys.join(" or "))))
}

async fn ids_by_number(
    mut sql: impl Sql,
    number: i64,
    include_deleted: bool,
) -> Result<Vec<String>> {
    let mut conn = sql.conn().await?;
    let rows: Vec<(String,)> = if include_deleted {
        sqlx::query_as(
            "SELECT keys.key FROM tasks t JOIN task_keys keys ON keys.task_id = t.id
             WHERE t.number = ? ORDER BY t.project_id, keys.key",
        )
        .bind(number)
        .fetch_all(&mut *conn)
        .await?
    } else {
        sqlx::query_as(
            "SELECT keys.key FROM tasks t JOIN task_keys keys ON keys.task_id = t.id
             WHERE t.number = ? AND t.deleted_at IS NULL ORDER BY t.project_id, keys.key",
        )
        .bind(number)
        .fetch_all(&mut *conn)
        .await?
    };
    Ok(rows.into_iter().map(|(key,)| key).collect())
}

async fn lookup_task_with(
    mut sql: impl Sql,
    id: &str,
    include_deleted: bool,
) -> Result<Option<TaskKey>> {
    let mut conn = sql.conn().await?;
    let normalized = fold_task_key_case(id);
    let row: Option<(String,)> = if include_deleted {
        sqlx::query_as("SELECT key FROM task_keys WHERE key = ? OR key = ? LIMIT 1")
            .bind(id)
            .bind(normalized)
            .fetch_optional(&mut *conn)
            .await?
    } else {
        sqlx::query_as(
            "SELECT key FROM task_keys WHERE (key = ? OR key = ?) AND deleted_at IS NULL LIMIT 1",
        )
        .bind(id)
        .bind(normalized)
        .fetch_optional(&mut *conn)
        .await?
    };
    Ok(row.map(|(key,)| TaskKey::from(key)))
}

pub(crate) async fn lookup_task(mut sql: impl Sql, id: &str) -> Result<Option<TaskKey>> {
    let mut conn = sql.conn().await?;
    if let Some(StableRef::Task(target)) = StableRef::parse(id) {
        return target
            .resolve_task_key(&mut *conn)
            .await
            .map(|key| key.map(TaskKey::from));
    }
    lookup_task_with(&mut *conn, id, false).await
}

pub async fn resolve_task_id_any_str(mut sql: impl Sql, id: &str) -> Result<TaskKey> {
    let mut conn = sql.conn().await?;
    let trimmed = id.trim();
    if is_bare_number(trimmed) {
        let number: i64 = trimmed
            .parse()
            .map_err(|error: std::num::ParseIntError| AppError::validation(error.to_string()))?;
        let candidates = ids_by_number(&mut *conn, number, true).await?;
        if candidates.is_empty() {
            return Err(AppError::validation(format!(
                "task id must be 'PREFIX-NUMBER' - no task {number} in the backlog"
            )));
        }
        return Err(AppError::validation(format!(
            "task id must be 'PREFIX-NUMBER' - use {}",
            candidates.join(", ")
        )));
    }
    let key = TaskKey::parse(trimmed)?;
    return resolve_task_id_any(&mut *conn, &key).await;
}

pub async fn resolve_task_id_any(mut sql: impl Sql, key: &TaskKey) -> Result<TaskKey> {
    let mut conn = sql.conn().await?;
    if let Some(found) = lookup_task_with(&mut *conn, key.as_str(), true).await? {
        return Ok(found);
    }
    let hint = hint_for_full_id(&mut *conn, key.as_str()).await?;
    match hint {
        Some(hint) => Err(AppError::missing_with_hint(key, hint)),
        None => Err(AppError::missing(key)),
    }
}

pub async fn resolve_task_id_str(mut sql: impl Sql, id: &str) -> Result<TaskKey> {
    let mut conn = sql.conn().await?;
    let trimmed = id.trim();
    if is_bare_number(trimmed) {
        let number: i64 = trimmed
            .parse()
            .map_err(|error: std::num::ParseIntError| AppError::validation(error.to_string()))?;
        let candidates = ids_by_number(&mut *conn, number, false).await?;
        if candidates.is_empty() {
            return Err(AppError::validation(format!(
                "task id must be 'PREFIX-NUMBER' - no task {number} in the backlog"
            )));
        }
        return Err(AppError::validation(format!(
            "task id must be 'PREFIX-NUMBER' - use {}",
            candidates.join(", ")
        )));
    }
    let key = TaskKey::parse(trimmed)?;
    resolve_task_id(&mut *conn, &key).await
}

pub async fn resolve_task_id_str_scoped(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    id: &str,
) -> Result<TaskKey> {
    let mut conn = sql.conn().await?;
    let trimmed = id.trim();
    if is_bare_number(trimmed) {
        let number: i64 = trimmed
            .parse()
            .map_err(|error: std::num::ParseIntError| AppError::validation(error.to_string()))?;
        let candidates = ids_by_number(&mut *conn, number, false).await?;
        if candidates.is_empty() {
            return Err(AppError::validation(format!(
                "task id must be 'PREFIX-NUMBER' - no task {number} in the backlog"
            )));
        }
        return Err(AppError::validation(format!(
            "task id must be 'PREFIX-NUMBER' - use {}",
            candidates.join(", ")
        )));
    }
    let key = TaskKey::parse(trimmed)?;
    resolve_task_id_scoped(&mut *conn, scope, &key).await
}

pub async fn resolve_task_id_scoped(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    key: &TaskKey,
) -> Result<TaskKey> {
    let mut conn = sql.conn().await?;
    if let Some(found) = lookup_task(&mut *conn, key.as_str()).await? {
        let visible = crate::access::project_of_task(&mut *conn, &found)
            .await?
            .is_some_and(|project| scope.allows(project.as_str()));
        if visible {
            return Ok(found);
        }
        return Err(AppError::missing(key));
    }
    let hint = hint_for_full_id(&mut *conn, key.as_str()).await?;
    match hint {
        Some(hint) => Err(AppError::missing_with_hint(key, hint)),
        None => Err(AppError::missing(key)),
    }
}

pub async fn resolve_task_id(mut sql: impl Sql, key: &TaskKey) -> Result<TaskKey> {
    let mut conn = sql.conn().await?;
    if let Some(found) = lookup_task(&mut *conn, key.as_str()).await? {
        return Ok(found);
    }
    let hint = hint_for_full_id(&mut *conn, key.as_str()).await?;
    match hint {
        Some(hint) => Err(AppError::missing_with_hint(key, hint)),
        None => Err(AppError::missing(key)),
    }
}

async fn epic_candidates(mut sql: impl Sql, number: i64, project_id: &str) -> Result<Vec<String>> {
    let mut conn = sql.conn().await?;
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT keys.key FROM tasks t JOIN task_keys keys ON keys.task_id = t.id
         WHERE t.number = ? AND t.project_id = ? AND t.deleted_at IS NULL ORDER BY keys.key",
    )
    .bind(number)
    .bind(project_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|(key,)| key).collect())
}

pub async fn resolve_epic_id(
    mut sql: impl Sql,
    id: &str,
    project_id: &str,
    self_key: Option<&str>,
) -> Result<TaskKey> {
    let mut conn = sql.conn().await?;
    let trimmed = id.trim();
    let key = if is_bare_number(trimmed) {
        let number: i64 = trimmed
            .parse()
            .map_err(|error: std::num::ParseIntError| AppError::validation(error.to_string()))?;
        let candidates = epic_candidates(&mut *conn, number, project_id).await?;
        match candidates.len() {
            0 => {
                return Err(AppError::validation(format!(
                    "epic id must be 'PREFIX-NUMBER' - no epic {number} in project {project_id}"
                )));
            }
            1 => TaskKey::from(candidates[0].clone()),
            _ => {
                return Err(AppError::validation(format!(
                    "epic id must be 'PREFIX-NUMBER' - use {}",
                    candidates.join(", ")
                )));
            }
        }
    } else {
        let key = TaskKey::parse(trimmed)?;
        lookup_task(&mut *conn, key.as_str())
            .await?
            .ok_or_else(|| AppError::missing(&EpicRef(key.as_str())))?
    };

    if let Some(self_key) = self_key
        && self_key == key.as_str()
    {
        return Err(AppError::validation("a task cannot be its own epic"));
    }

    let row: Option<(String, i64)> = sqlx::query_as(
        "SELECT project_id, is_epic FROM tasks
         WHERE id = (SELECT task_id FROM task_keys WHERE key = ?) AND deleted_at IS NULL",
    )
    .bind(key.as_str())
    .fetch_optional(&mut *conn)
    .await?;
    let Some((epic_project, is_epic)) = row else {
        return Err(AppError::missing(&EpicRef(key.as_str())));
    };
    if is_epic != 1 {
        return Err(AppError::validation(format!(
            "{} is not an epic",
            key.as_str()
        )));
    }
    if epic_project != project_id {
        return Err(AppError::validation("epic must belong to the same project"));
    }

    if let Some(self_key) = self_key {
        let mut cursor = Some(key.clone());
        let mut hops = 0;
        while let Some(current) = cursor {
            if current.as_str() == self_key {
                return Err(AppError::validation(
                    "setting this epic would create a cycle",
                ));
            }
            hops += 1;
            if hops > 64 {
                break;
            }
            let parent: Option<(Option<String>,)> = sqlx::query_as(
                "SELECT (SELECT key FROM task_keys WHERE task_id = tasks.epic_id) FROM tasks
                 WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
            )
            .bind(current.as_str())
            .fetch_optional(&mut *conn)
            .await?;
            cursor = parent.and_then(|(parent,)| parent).map(TaskKey::from);
        }
    }
    Ok(key)
}

async fn scope_choices(mut sql: impl Sql, project_id: &str) -> Result<String> {
    let mut conn = sql.conn().await?;
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, name FROM scopes WHERE project_id = ? ORDER BY name")
            .bind(project_id)
            .fetch_all(&mut *conn)
            .await?;
    if rows.is_empty() {
        return Ok(format!(
            "project {project_id} has no scopes: create one with scopes_create {{project_id: \"{project_id}\", name}}."
        ));
    }
    let listed: Vec<String> = rows
        .iter()
        .map(|(id, name)| format!("{name} ({id})"))
        .collect();
    Ok(format!(
        "Scopes of {project_id}: {}. See scopes_list {{project_id: \"{project_id}\"}} or create one with scopes_create {{project_id, name}}.",
        listed.join(", ")
    ))
}

async fn validate_scope(mut sql: impl Sql, scope_id: i64, project_id: &str) -> Result<()> {
    let mut conn = sql.conn().await?;
    let row: Option<(String,)> = sqlx::query_as("SELECT project_id FROM scopes WHERE id = ?")
        .bind(scope_id)
        .fetch_optional(&mut *conn)
        .await?;
    let Some((scope_project,)) = row else {
        return Err(AppError::missing(&ScopeId::new(scope_id)));
    };
    if scope_project != project_id {
        return Err(AppError::validation(
            "scope must belong to the same project",
        ));
    }
    Ok(())
}

pub async fn resolve_scope_ref(
    mut sql: impl Sql,
    scope_id: Option<i64>,
    scope: PatchField<&str>,
    project_id: &str,
) -> Result<Option<i64>> {
    let mut conn = sql.conn().await?;
    if let Some(id) = scope_id
        && matches!(scope, PatchField::Null)
    {
        return Err(AppError::validation(format!(
            "scope is null, scope_id is {id}"
        )));
    }
    let name = scope.get().copied().map(str::trim);
    let mut resolved = None;
    if let Some(name) = name {
        if name.is_empty() {
            return Err(AppError::validation(
                "scope name is empty: pass null to clear the scope, or the name of a scope of the project",
            ));
        }
        let found = find_scope_by_name(&mut *conn, &ProjectId::new(project_id), name)
            .await?
            .map(|scope| scope.id.get());
        let Some(id) = found else {
            return Err(AppError::validation(format!(
                "unknown scope \"{name}\" in project {project_id}. {}",
                scope_choices(&mut *conn, project_id).await?
            )));
        };
        if let Some(explicit) = scope_id
            && explicit != id
        {
            return Err(AppError::validation(format!(
                "scope and scope_id disagree: scope \"{name}\" is scope {id}, scope_id is {explicit}"
            )));
        }
        resolved = Some(id);
    }
    let chosen = resolved.or(scope_id);
    if let Some(id) = chosen {
        validate_scope(&mut *conn, id, project_id).await?;
    }
    Ok(chosen)
}
