mod model;
mod rules;
mod store;

pub use model::{NewProject, Project, ProjectDetails, ProjectPatch, ProjectWithCounts, ScopeCount};
pub use rules::{
    normalize_prefix, normalize_repo, optional_repo, project_prefix_error, repo_error,
    require_repo, slugify_project_slug,
};
pub(crate) use store::project_by_id;
pub use store::{
    ensure_inbox, get_project, list_projects, project_by_repo, project_details, project_exists,
    project_with_counts, resolve_project_ref,
};

use self::rules::archive_base;
use self::store::{archive_counter, repo_conflict, repo_owner, unique_slug};
use crate::common::{SqliteWriteResult, now_iso};
use crate::ids::ProjectId;
use crate::{AppError, Result, Sql};

pub const INBOX_PROJECT_ID: &str = "inbox";
pub const INBOX_PROJECT_PREFIX: &str = "INB";
pub const RESERVED_PROJECT_PREFIXES: [&str; 1] = ["PL"];
pub const ARCHIVE_SEGMENT: &str = "ARCH";
pub const PROJECT_ID_MAX_LENGTH: usize = 40;
pub const REPO_MAX_LENGTH: usize = 200;

pub async fn create_project(mut sql: impl Sql, input: NewProject) -> Result<Project> {
    let mut conn = sql.conn().await?;
    let name = input.name.trim().to_string();
    let prefix = normalize_prefix(&input.prefix);
    let raw_repo = input.repo.flatten().unwrap_or_default();

    if name.is_empty() {
        return Err(AppError::validation("project name is required"));
    }
    if let Some(message) = project_prefix_error(&prefix) {
        return Err(AppError::validation(message));
    }
    let repo = optional_repo(&raw_repo)?;

    if let Some(repo) = &repo
        && let Some(owner) = repo_owner(&mut conn, repo, None).await?
    {
        return Err(repo_conflict(repo, owner));
    }
    let id = loop {
        let candidate = ProjectId::generate();
        let found: Option<(String,)> =
            sqlx::query_as("SELECT id FROM projects WHERE id = ? COLLATE NOCASE")
                .bind(candidate.as_str())
                .fetch_optional(&mut *conn)
                .await?;
        if found.is_none() {
            break candidate;
        }
    };
    let slug = unique_slug(&mut conn, &slugify_project_slug(&name), None).await?;

    sqlx::query(
        "INSERT INTO projects (id, slug, name, prefix, repo, created_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(id.as_str())
    .bind(&slug)
    .bind(&name)
    .bind(&prefix)
    .bind(&repo)
    .bind(now_iso())
    .execute(&mut *conn)
    .await
    .conflict_with("project id, slug, prefix or repository already exists")?;

    project_by_id(&mut conn, id.as_str())
        .await?
        .ok_or_else(|| AppError::unexpected(format!("project {id} disappeared after insert")))
}

pub async fn update_project(mut sql: impl Sql, id: &str, patch: ProjectPatch) -> Result<Project> {
    let mut conn = sql.conn().await?;
    let Some(current) = project_by_id(&mut conn, id).await? else {
        return Err(AppError::not_found(format!("project {id} not found")));
    };

    if patch.archived == Some(true) && id == INBOX_PROJECT_ID {
        return Err(AppError::validation("inbox cannot be archived"));
    }

    let mut name = current.name.clone();
    let mut slug = current.slug.clone();
    let mut prefix = current.prefix.as_str().to_string();
    let repo = if patch.repo.is_set() {
        let raw = patch.repo.get().map(String::as_str).unwrap_or_default();
        let repo = optional_repo(raw)?;
        if let Some(repo) = &repo
            && let Some(owner) = repo_owner(&mut conn, repo, Some(id)).await?
        {
            return Err(repo_conflict(repo, owner));
        }
        repo
    } else {
        current.repo.clone()
    };
    let archived_at = patch
        .archived
        .map(|archived| archived.then(now_iso))
        .unwrap_or_else(|| current.archived_at.clone());

    if let Some(raw_name) = patch.name {
        name = raw_name.trim().to_string();
        if name.is_empty() {
            return Err(AppError::validation("project name is required"));
        }
        slug = unique_slug(&mut conn, &slugify_project_slug(&name), Some(id)).await?;
    }

    if patch.archived == Some(true) && current.archived_at.is_none() {
        let prefix_base = archive_base(&prefix, ARCHIVE_SEGMENT).to_string();
        let slug_base = archive_base(&slug, &ARCHIVE_SEGMENT.to_lowercase()).to_string();
        let counter = archive_counter(&mut conn, &prefix_base, &slug_base, id).await?;
        prefix = format!("{prefix_base}-{ARCHIVE_SEGMENT}{counter}");
        slug = format!("{slug_base}-{}{counter}", ARCHIVE_SEGMENT.to_lowercase());
    } else if patch.archived == Some(false) && current.archived_at.is_some() {
        let prefix_base = archive_base(&prefix, ARCHIVE_SEGMENT).to_string();
        let slug_base = archive_base(&slug, &ARCHIVE_SEGMENT.to_lowercase()).to_string();
        let prefix_taken: Option<(String,)> =
            sqlx::query_as("SELECT id FROM projects WHERE prefix = ? COLLATE NOCASE AND id <> ?")
                .bind(&prefix_base)
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?;
        let slug_taken: Option<(String,)> =
            sqlx::query_as("SELECT id FROM projects WHERE slug = ? COLLATE NOCASE AND id <> ?")
                .bind(&slug_base)
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?;
        if prefix_taken.is_none() && slug_taken.is_none() {
            prefix = prefix_base;
            slug = slug_base;
        }
    }

    sqlx::query(
        "UPDATE projects SET name = ?, slug = ?, prefix = ?, repo = ?, archived_at = ? WHERE id = ?",
    )
    .bind(&name)
    .bind(&slug)
    .bind(&prefix)
    .bind(&repo)
    .bind(&archived_at)
    .bind(id)
    .execute(&mut *conn)
    .await
    .conflict_with("project repository already exists")?;

    project_by_id(&mut conn, id)
        .await?
        .ok_or_else(|| AppError::unexpected(format!("project {id} disappeared after update")))
}

#[cfg(test)]
mod tests;
