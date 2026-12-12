use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Serialize;
use sqlx::{FromRow, Row, sqlite::SqliteRow};

use crate::PatchField;
use crate::common::Status;
use crate::ids::{Prefix, ProjectId, ScopeId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Project {
    #[schemars(
        description = "Immutable generated project id used as project_id in every operation."
    )]
    pub id: ProjectId,
    #[schemars(
        description = "Name-derived label of the project; it changes on rename and is not an address."
    )]
    pub slug: String,
    pub name: String,
    pub prefix: Prefix,
    pub repo: Option<String>,
    pub created_at: String,
    pub archived_at: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewProject {
    pub name: String,
    pub prefix: String,
    pub repo: Option<Option<String>>,
}

#[derive(Debug, Clone, Default)]
pub struct ProjectPatch {
    pub name: Option<String>,
    pub archived: Option<bool>,
    pub repo: PatchField<String>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ProjectWithCounts {
    #[serde(flatten)]
    pub project: Project,
    pub task_counts: BTreeMap<Status, i64>,
    pub epic_counts: BTreeMap<Status, i64>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ScopeCount {
    pub scope_id: ScopeId,
    pub name: String,
    pub tasks: i64,
    pub epics: i64,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ProjectDetails {
    #[serde(flatten)]
    pub project: Project,
    pub task_counts: BTreeMap<Status, i64>,
    pub epic_counts: BTreeMap<Status, i64>,
    pub scope_counts: Vec<ScopeCount>,
}

impl<'r> FromRow<'r, SqliteRow> for Project {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        let id = ProjectId::new(row.get::<String, _>("id"));
        Ok(Project {
            id,
            slug: row.get("slug"),
            name: row.get("name"),
            prefix: Prefix::new(row.get::<String, _>("prefix")),
            repo: row.get("repo"),
            created_at: row.get("created_at"),
            archived_at: row.get("archived_at"),
        })
    }
}
