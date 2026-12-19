use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::{QueryBuilder, Sqlite};

use crate::actor::Actor;
use crate::common::ids::{ProjectId, WebhookTokenId};
use crate::{AppError, Result, Sql};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum InstanceRole {
    Admin,
    Member,
}

impl InstanceRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Member => "member",
        }
    }
}

impl fmt::Display for InstanceRole {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl TryFrom<&str> for InstanceRole {
    type Error = String;

    fn try_from(value: &str) -> std::result::Result<Self, Self::Error> {
        match value {
            "admin" => Ok(Self::Admin),
            "member" => Ok(Self::Member),
            other => Err(format!("role must be admin or member, got {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProjectRole {
    Read,
    Write,
}

impl ProjectRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }

    pub fn allows(self, required: Self) -> bool {
        matches!(self, Self::Write) || required == Self::Read
    }
}

impl fmt::Display for ProjectRole {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl TryFrom<&str> for ProjectRole {
    type Error = String;

    fn try_from(value: &str) -> std::result::Result<Self, Self::Error> {
        match value {
            "read" => Ok(Self::Read),
            "write" => Ok(Self::Write),
            other => Err(format!("role must be read or write, got {other}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    actor: Actor,
    instance_role: InstanceRole,
    projects: BTreeMap<ProjectId, ProjectRole>,
}

impl Principal {
    pub fn new(
        actor: Actor,
        instance_role: InstanceRole,
        grants: impl IntoIterator<Item = (ProjectId, ProjectRole)>,
    ) -> Self {
        let projects = grants
            .into_iter()
            .map(|(project, role)| (ProjectId::new(project.as_str().to_ascii_lowercase()), role))
            .collect();
        Self {
            actor,
            instance_role,
            projects,
        }
    }

    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    pub fn instance_role(&self) -> InstanceRole {
        self.instance_role
    }

    pub fn projects(&self) -> &BTreeMap<ProjectId, ProjectRole> {
        &self.projects
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    Local,
    User(Principal),
    Webhook {
        project_id: ProjectId,
        token_id: WebhookTokenId,
    },
}

impl Access {
    pub fn local() -> Self {
        Self::Local
    }

    pub fn user(principal: Principal) -> Self {
        Self::User(principal)
    }

    pub fn webhook(project_id: ProjectId, token_id: WebhookTokenId) -> Self {
        Self::Webhook {
            project_id,
            token_id,
        }
    }

    pub fn webhook_project(&self) -> Option<(&ProjectId, &WebhookTokenId)> {
        match self {
            Self::Webhook {
                project_id,
                token_id,
            } => Some((project_id, token_id)),
            Self::Local | Self::User(_) => None,
        }
    }

    pub fn actor(&self) -> Option<&Actor> {
        match self {
            Self::Local | Self::Webhook { .. } => None,
            Self::User(principal) => Some(principal.actor()),
        }
    }

    pub fn instance_role(&self) -> Option<InstanceRole> {
        match self {
            Self::Local | Self::Webhook { .. } => None,
            Self::User(principal) => Some(principal.instance_role()),
        }
    }

    pub fn is_admin(&self) -> bool {
        match self {
            Self::Local => true,
            Self::User(principal) => principal.instance_role() == InstanceRole::Admin,
            Self::Webhook { .. } => false,
        }
    }

    pub fn require_admin(&self) -> Result<()> {
        if self.is_admin() {
            Ok(())
        } else {
            Err(crate::AccessError::AdministratorRequired.into())
        }
    }

    pub fn project_role(&self, project: &str) -> Option<ProjectRole> {
        match self {
            Self::Local => Some(ProjectRole::Write),
            Self::User(principal) if principal.instance_role() == InstanceRole::Admin => {
                Some(ProjectRole::Write)
            }
            Self::User(principal) => principal
                .projects()
                .get(&ProjectId::new(project.to_ascii_lowercase()))
                .copied(),
            Self::Webhook { .. } => None,
        }
    }

    pub fn require_write(&self, project: &str) -> Result<()> {
        self.check_write(project, || AppError::missing(&ProjectId::new(project)))
    }

    pub fn check_write(&self, project: &str, hidden: impl FnOnce() -> AppError) -> Result<()> {
        match self.project_role(project) {
            Some(role) if role.allows(ProjectRole::Write) => Ok(()),
            Some(_) => Err(crate::AccessError::ProjectWriteRequired {
                project: project.to_string(),
            }
            .into()),
            None => Err(hidden()),
        }
    }

    pub fn dictionary_write(&self) -> Result<()> {
        let allowed = match self {
            Self::Local => true,
            Self::User(principal) if principal.instance_role() == InstanceRole::Admin => true,
            Self::User(principal) => principal
                .projects()
                .values()
                .any(|role| role.allows(ProjectRole::Write)),
            Self::Webhook { .. } => false,
        };
        if allowed {
            Ok(())
        } else {
            Err(crate::AccessError::AnyProjectWriteRequired.into())
        }
    }

    pub fn read_scope(&self) -> ReadScope {
        match self {
            Self::Local => ReadScope {
                inner: ReadScopeInner::All,
            },
            Self::User(principal) if principal.instance_role() == InstanceRole::Admin => {
                ReadScope {
                    inner: ReadScopeInner::All,
                }
            }
            Self::User(principal) => ReadScope {
                inner: ReadScopeInner::Projects(principal.projects().keys().cloned().collect()),
            },
            Self::Webhook { .. } => ReadScope {
                inner: ReadScopeInner::Projects(BTreeSet::new()),
            },
        }
    }

    pub fn access_fingerprint(&self) -> String {
        match self {
            Self::Local => "local".to_owned(),
            Self::User(principal) => {
                let grants = principal
                    .projects()
                    .iter()
                    .map(|(project, role)| format!("{}:{}", project.as_str(), role.as_str()))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "user:{}:{}:{grants}",
                    principal.actor().id,
                    principal.instance_role().as_str()
                )
            }
            Self::Webhook {
                project_id,
                token_id,
            } => format!("webhook:{}:{}", project_id.as_str(), token_id.as_str()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ReadScopeInner {
    All,
    Projects(BTreeSet<ProjectId>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadScope {
    inner: ReadScopeInner,
}

impl ReadScope {
    pub fn allows(&self, project: &str) -> bool {
        match &self.inner {
            ReadScopeInner::All => true,
            ReadScopeInner::Projects(projects) => {
                projects.contains(&ProjectId::new(project.to_ascii_lowercase()))
            }
        }
    }

    pub(crate) fn is_all(&self) -> bool {
        matches!(self.inner, ReadScopeInner::All)
    }

    pub(crate) fn is_empty(&self) -> bool {
        matches!(&self.inner, ReadScopeInner::Projects(projects) if projects.is_empty())
    }

    pub(crate) fn push_project_filter(&self, qb: &mut QueryBuilder<Sqlite>, column: ProjectColumn) {
        let ReadScopeInner::Projects(projects) = &self.inner else {
            return;
        };
        if projects.is_empty() {
            qb.push(" AND 0");
            return;
        }
        qb.push(" AND ")
            .push(column.sql())
            .push(" COLLATE NOCASE IN (");
        let mut separated = qb.separated(", ");
        for project in projects {
            separated.push_bind(project.as_str().to_owned());
        }
        separated.push_unseparated(")");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectColumn {
    ProjectId,
    ProjectIdOnProjects,
    DocumentAlias,
    Document,
    Task,
    TaskAlias,
    PlanVisibleTask,
}

impl ProjectColumn {
    fn sql(self) -> &'static str {
        match self {
            Self::ProjectId => "project_id",
            Self::ProjectIdOnProjects => "id",
            Self::DocumentAlias => "d.project_id",
            Self::Document => "documents.project_id",
            Self::Task => "tasks.project_id",
            Self::TaskAlias => "t.project_id",
            Self::PlanVisibleTask => "tv.project_id",
        }
    }
}

pub async fn project_of_task(mut sql: impl Sql, key: &crate::TaskKey) -> Result<Option<ProjectId>> {
    let mut conn = sql.conn().await?;
    let row: Option<String> = sqlx::query_scalar(
        "SELECT tasks.project_id FROM tasks JOIN task_keys ON task_keys.task_id = tasks.id WHERE task_keys.key = ?",
    )
    .bind(key.as_str())
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.map(ProjectId::new))
}

pub async fn project_of_task_id(mut sql: impl Sql, task_id: &str) -> Result<Option<ProjectId>> {
    let mut conn = sql.conn().await?;
    let row: Option<String> = sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = ?")
        .bind(task_id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(row.map(ProjectId::new))
}

pub async fn project_of_comment(
    mut sql: impl Sql,
    id: &crate::CommentId,
) -> Result<Option<ProjectId>> {
    let mut conn = sql.conn().await?;
    let row: Option<String> = sqlx::query_scalar(
        "SELECT tasks.project_id FROM tasks JOIN task_comments ON task_comments.task_id = tasks.id WHERE task_comments.id = ?",
    )
    .bind(id.as_str())
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.map(ProjectId::new))
}

pub async fn project_of_attachment(
    mut sql: impl Sql,
    id: &crate::AttachmentId,
) -> Result<Option<ProjectId>> {
    let mut conn = sql.conn().await?;
    let row: Option<String> = sqlx::query_scalar(
        "SELECT tasks.project_id FROM tasks JOIN task_attachments ON task_attachments.task_id = tasks.id WHERE task_attachments.id = ?",
    )
    .bind(id.as_str())
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.map(ProjectId::new))
}

pub async fn project_of_document(
    mut sql: impl Sql,
    id: &crate::DocumentId,
) -> Result<Option<ProjectId>> {
    let mut conn = sql.conn().await?;
    let row: Option<String> = sqlx::query_scalar("SELECT project_id FROM documents WHERE id = ?")
        .bind(id.as_str())
        .fetch_optional(&mut *conn)
        .await?;
    Ok(row.map(ProjectId::new))
}

pub async fn project_of_scope(mut sql: impl Sql, id: crate::ScopeId) -> Result<Option<ProjectId>> {
    let mut conn = sql.conn().await?;
    let row: Option<String> = sqlx::query_scalar("SELECT project_id FROM scopes WHERE id = ?")
        .bind(id.get())
        .fetch_optional(&mut *conn)
        .await?;
    Ok(row.map(ProjectId::new))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_roles_and_normalizes_project_ids() {
        assert_eq!(InstanceRole::try_from("admin"), Ok(InstanceRole::Admin));
        assert_eq!(InstanceRole::try_from("member"), Ok(InstanceRole::Member));
        assert_eq!(ProjectRole::try_from("read"), Ok(ProjectRole::Read));
        assert_eq!(ProjectRole::try_from("write"), Ok(ProjectRole::Write));
        assert!(ProjectRole::try_from("owner").is_err());
    }

    #[test]
    fn write_grant_includes_read_access() {
        let principal = Principal::new(
            Actor::new(crate::UserId::generate().unwrap(), "name"),
            InstanceRole::Member,
            [(ProjectId::new("proj"), ProjectRole::Write)],
        );
        let access = Access::user(principal);
        assert!(access.require_write("PROJ").is_ok());
        assert!(access.read_scope().allows("Proj"));
        assert_eq!(access.project_role("other"), None);
    }
}
