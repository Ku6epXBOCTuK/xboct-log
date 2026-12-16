use xboct_log_core::{AppError, Db, ProjectRole, Result, project_exists};

use crate::auth::AuthStore;

pub async fn grant_project_role(
    store: &AuthStore,
    core_db: &Db,
    username: &str,
    project_id: &str,
    role: ProjectRole,
) -> Result<()> {
    let project_id = project_id.trim();
    if project_id.is_empty() {
        return Err(AppError::validation("project_id must not be empty"));
    }
    if !project_exists(core_db, project_id).await? {
        return Err(AppError::not_found(format!(
            "project {project_id} not found"
        )));
    }
    store.put_project_grant(username, project_id, role).await
}
