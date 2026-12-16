use sqlx::SqliteConnection;

use super::rules::require_repo;
use super::{
    ARCHIVE_SEGMENT, INBOX_PROJECT_ID, INBOX_PROJECT_PREFIX, Project, ProjectDetails,
    ProjectWithCounts, ScopeCount,
};
use crate::common::now_iso;
use crate::fetch::fetch_by_id;
use crate::ids::{ProjectId, ScopeId};
use crate::{AppError, Result, Sql};

pub async fn slug_taken(
    connection: &mut SqliteConnection,
    candidate: &str,
    except_id: Option<&str>,
) -> Result<bool> {
    let found: Option<(String,)> = sqlx::query_as(
        "SELECT id FROM projects WHERE slug = ? COLLATE NOCASE AND (? IS NULL OR id <> ?)",
    )
    .bind(candidate)
    .bind(except_id)
    .bind(except_id)
    .fetch_optional(&mut *connection)
    .await?;
    Ok(found.is_some())
}

pub async fn unique_slug(
    connection: &mut SqliteConnection,
    base: &str,
    except_id: Option<&str>,
) -> Result<String> {
    if !slug_taken(connection, base, except_id).await? {
        return Ok(base.to_string());
    }
    let mut counter = 2;
    loop {
        let candidate = format!("{base}-{counter}");
        if !slug_taken(connection, &candidate, except_id).await? {
            return Ok(candidate);
        }
        counter += 1;
    }
}

pub async fn archive_counter(
    connection: &mut SqliteConnection,
    prefix_base: &str,
    slug_base: &str,
    except_id: &str,
) -> Result<usize> {
    let mut counter = 1;
    loop {
        let prefix = format!("{prefix_base}-{ARCHIVE_SEGMENT}{counter}");
        let slug = format!("{slug_base}-{}{counter}", ARCHIVE_SEGMENT.to_lowercase());
        let taken: Option<(String,)> = sqlx::query_as(
            "SELECT id FROM projects
             WHERE (prefix = ? COLLATE NOCASE OR slug = ? COLLATE NOCASE)
               AND id <> ? LIMIT 1",
        )
        .bind(&prefix)
        .bind(&slug)
        .bind(except_id)
        .fetch_optional(&mut *connection)
        .await?;
        if taken.is_none() {
            return Ok(counter);
        }
        counter += 1;
    }
}

pub async fn project_by_id(connection: &mut SqliteConnection, id: &str) -> Result<Option<Project>> {
    fetch_by_id(
        sqlx::query("SELECT id, slug, name, prefix, repo, created_at, archived_at FROM projects WHERE id = ? COLLATE NOCASE").bind(id),
        &mut *connection,
    )
    .await
}

pub async fn project_exists(mut sql: impl Sql, id: &str) -> Result<bool> {
    let mut conn = sql.conn().await?;
    let found: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM projects WHERE id = ? COLLATE NOCASE")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    Ok(found.is_some())
}

pub async fn get_project(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    id: &str,
) -> Result<Option<Project>> {
    let mut conn = sql.conn().await?;
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT id, slug, name, prefix, repo, created_at, archived_at FROM projects WHERE id = ",
    );
    qb.push_bind(id.to_owned());
    qb.push(" COLLATE NOCASE");
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::ProjectIdOnProjects);
    qb.build_query_as::<Project>()
        .fetch_optional(&mut *conn)
        .await
        .map_err(AppError::from)
}

pub async fn ensure_inbox(mut sql: impl Sql) -> Result<Project> {
    let mut conn = sql.conn().await?;
    if let Some(existing) = project_by_id(&mut conn, INBOX_PROJECT_ID).await? {
        if existing.archived_at.is_none() {
            return Ok(existing);
        }
        sqlx::query("UPDATE projects SET archived_at = NULL WHERE id = ?")
            .bind(INBOX_PROJECT_ID)
            .execute(&mut *conn)
            .await?;
        return project_by_id(&mut conn, INBOX_PROJECT_ID)
            .await?
            .ok_or_else(|| AppError::unexpected("the inbox disappeared after unarchiving"));
    }

    let clash: Option<(String, String)> =
        sqlx::query_as("SELECT id, name FROM projects WHERE prefix = ? COLLATE NOCASE")
            .bind(INBOX_PROJECT_PREFIX)
            .fetch_optional(&mut *conn)
            .await?;
    if let Some((id, name)) = clash {
        return Err(AppError::unexpected(format!(
            "cannot create Inbox: prefix {INBOX_PROJECT_PREFIX} is taken by project \"{name}\" ({id})"
        )));
    }

    sqlx::query(
        "INSERT INTO projects (id, slug, name, prefix, created_at) VALUES (?, ?, 'Inbox', ?, ?)",
    )
    .bind(INBOX_PROJECT_ID)
    .bind(INBOX_PROJECT_ID)
    .bind(INBOX_PROJECT_PREFIX)
    .bind(now_iso())
    .execute(&mut *conn)
    .await?;

    project_by_id(&mut conn, INBOX_PROJECT_ID)
        .await?
        .ok_or_else(|| AppError::unexpected("the inbox disappeared after creating it"))
}

pub async fn resolve_project_ref(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    reference: &str,
) -> Result<Option<Project>> {
    let mut conn = sql.conn().await?;
    let trimmed = reference.trim();
    if let Some(project) = get_project(&mut *conn, scope, trimmed).await? {
        return Ok(Some(project));
    }
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT id, slug, name, prefix, repo, created_at, archived_at FROM projects WHERE prefix = ",
    );
    qb.push_bind(trimmed.to_owned());
    qb.push(" COLLATE NOCASE");
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::ProjectIdOnProjects);
    qb.build_query_as::<Project>()
        .fetch_optional(&mut *conn)
        .await
        .map_err(AppError::from)
}

pub async fn list_projects(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    include_archived: bool,
) -> Result<Vec<Project>> {
    let mut conn = sql.conn().await?;
    let mut qb = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT id, slug, name, prefix, repo, created_at, archived_at FROM projects WHERE 1 = 1",
    );
    if !include_archived {
        qb.push(" AND archived_at IS NULL");
    }
    scope.push_project_filter(&mut qb, crate::access::ProjectColumn::ProjectIdOnProjects);
    qb.push(" ORDER BY CASE WHEN id = ")
        .push_bind(INBOX_PROJECT_ID)
        .push(" THEN 0 ELSE 1 END, name");
    qb.build_query_as::<Project>()
        .fetch_all(&mut *conn)
        .await
        .map_err(AppError::from)
}

pub async fn repo_owner(
    connection: &mut SqliteConnection,
    repo: &str,
    except_id: Option<&str>,
) -> Result<Option<(String, String)>> {
    sqlx::query_as(
        "SELECT id, name FROM projects
         WHERE repo = ? COLLATE NOCASE AND (? IS NULL OR id <> ?)",
    )
    .bind(repo)
    .bind(except_id)
    .bind(except_id)
    .fetch_optional(&mut *connection)
    .await
    .map_err(AppError::from)
}

pub fn repo_conflict(repo: &str, owner: (String, String)) -> AppError {
    AppError::conflict(format!(
        "repository {repo} already belongs to project \"{}\" ({})",
        owner.1, owner.0
    ))
}

pub async fn project_by_repo(mut sql: impl Sql, repo: &str) -> Result<Option<Project>> {
    let mut conn = sql.conn().await?;
    let normalized = require_repo(repo)?;
    fetch_by_id(
        sqlx::query("SELECT id, slug, name, prefix, repo, created_at, archived_at FROM projects WHERE repo = ? COLLATE NOCASE").bind(normalized),
        &mut *conn,
    )
    .await
}

pub async fn project_with_counts(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    project: Project,
) -> Result<ProjectWithCounts> {
    let mut conn = sql.conn().await?;
    let project = get_project(&mut *conn, scope, project.id.as_str())
        .await?
        .ok_or_else(|| AppError::not_found(format!("project {} not found", project.id)))?;
    let task_counts =
        crate::tasks::count_by_status(&mut *conn, scope, Some(project.id.as_str()), false).await?;
    let epic_counts =
        crate::tasks::count_by_status(&mut *conn, scope, Some(project.id.as_str()), true).await?;
    Ok(ProjectWithCounts {
        project,
        task_counts,
        epic_counts,
    })
}

pub async fn scope_counts(mut sql: impl Sql, project_id: &ProjectId) -> Result<Vec<ScopeCount>> {
    let mut conn = sql.conn().await?;
    let rows = sqlx::query_as::<_, (i64, String, i64, i64)>(
        "SELECT s.id, s.name,
                COUNT(CASE WHEN t.is_epic = 0 THEN 1 END) AS tasks,
                COUNT(CASE WHEN t.is_epic = 1 THEN 1 END) AS epics
         FROM scopes s
         LEFT JOIN tasks t ON t.scope_id = s.id AND t.deleted_at IS NULL
         WHERE s.project_id = ? COLLATE NOCASE
         GROUP BY s.id, s.name
         ORDER BY s.name",
    )
    .bind(project_id.as_str())
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(scope_id, name, tasks, epics)| ScopeCount {
            scope_id: ScopeId::new(scope_id),
            name,
            tasks,
            epics,
        })
        .collect())
}

pub async fn project_details(
    mut sql: impl Sql,
    scope: &crate::ReadScope,
    project: Project,
) -> Result<ProjectDetails> {
    let mut conn = sql.conn().await?;
    let project = get_project(&mut *conn, scope, project.id.as_str())
        .await?
        .ok_or_else(|| AppError::not_found(format!("project {} not found", project.id)))?;
    let task_counts =
        crate::tasks::count_by_status(&mut *conn, scope, Some(project.id.as_str()), false).await?;
    let epic_counts =
        crate::tasks::count_by_status(&mut *conn, scope, Some(project.id.as_str()), true).await?;
    let scope_counts = scope_counts(&mut *conn, &project.id).await?;
    Ok(ProjectDetails {
        project,
        task_counts,
        epic_counts,
        scope_counts,
    })
}
