use schemars::JsonSchema;
use serde::Serialize;
use sqlx::{QueryBuilder, SqliteConnection};

use crate::{
    ClosedReason, DocumentKind, DocumentStatus, Estimate, PlanStatus, Priority, Result, Sql, Status,
};

pub const MIN_GROUP: i64 = 5;

const LENGTH_BUCKETS: [Option<i64>; 4] = [Some(20), Some(100), Some(500), None];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ShapeFact {
    Rows {
        table: String,
        count: i64,
    },
    Deleted {
        table: String,
        count: i64,
    },
    Nulls {
        table: String,
        column: String,
        count: i64,
    },
    Length {
        table: String,
        column: String,
        max: Option<i64>,
        count: i64,
    },
    Value {
        table: String,
        column: String,
        value: String,
        count: i64,
    },
    Domain {
        table: String,
        column: String,
        values: Vec<String>,
    },
    Buckets {
        table: String,
        column: String,
        upper_bounds: Vec<Option<i64>>,
    },
    Relation {
        name: String,
        count: i64,
    },
}

impl ShapeFact {
    fn count(&self) -> i64 {
        match self {
            Self::Rows { count, .. }
            | Self::Deleted { count, .. }
            | Self::Nulls { count, .. }
            | Self::Length { count, .. }
            | Self::Value { count, .. }
            | Self::Relation { count, .. } => *count,
            Self::Domain { .. } | Self::Buckets { .. } => 0,
        }
    }

    fn is_frequency(&self) -> bool {
        matches!(
            self,
            Self::Nulls { .. } | Self::Length { .. } | Self::Value { .. }
        )
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DataShape {
    pub version: u8,
    pub min_group: i64,
    pub facts: Vec<ShapeFact>,
}

#[derive(Debug)]
enum ColumnSpec {
    Nulls(&'static str),
    Length {
        column: &'static str,
        buckets: &'static [Option<i64>],
    },
    Enum {
        column: &'static str,
        values: Vec<&'static str>,
    },
}

#[derive(Debug)]
struct TableSpec {
    name: &'static str,
    deleted: bool,
    columns: Vec<ColumnSpec>,
}

#[derive(Debug)]
struct RelationSpec {
    name: &'static str,
    table: &'static str,
    column: Option<&'static str>,
    flag: Option<&'static str>,
}

fn as_strings<T, const N: usize>(
    values: [T; N],
    to_str: fn(T) -> &'static str,
) -> Vec<&'static str> {
    values.into_iter().map(to_str).collect()
}

fn spec() -> (Vec<TableSpec>, Vec<RelationSpec>) {
    let tasks = TableSpec {
        name: "tasks",
        deleted: true,
        columns: vec![
            ColumnSpec::Length {
                column: "title",
                buckets: &LENGTH_BUCKETS,
            },
            ColumnSpec::Length {
                column: "description",
                buckets: &LENGTH_BUCKETS,
            },
            ColumnSpec::Enum {
                column: "status",
                values: as_strings(Status::ALL, Status::as_str),
            },
            ColumnSpec::Enum {
                column: "priority",
                values: as_strings(Priority::ALL, Priority::as_str),
            },
            ColumnSpec::Enum {
                column: "estimate",
                values: as_strings(
                    [
                        Estimate::Small,
                        Estimate::Medium,
                        Estimate::Large,
                        Estimate::ExtraLarge,
                    ],
                    Estimate::as_str,
                ),
            },
            ColumnSpec::Enum {
                column: "closed_reason",
                values: as_strings(ClosedReason::ALL, ClosedReason::as_str),
            },
            ColumnSpec::Nulls("description"),
            ColumnSpec::Nulls("epic_id"),
            ColumnSpec::Nulls("scope_id"),
            ColumnSpec::Nulls("assignee"),
            ColumnSpec::Nulls("closed_at"),
            ColumnSpec::Nulls("due_at"),
            ColumnSpec::Nulls("code_path"),
            ColumnSpec::Nulls("code_symbol"),
        ],
    };
    let projects = TableSpec {
        name: "projects",
        deleted: false,
        columns: vec![
            ColumnSpec::Length {
                column: "name",
                buckets: &LENGTH_BUCKETS,
            },
            ColumnSpec::Nulls("repo"),
        ],
    };
    let scopes = TableSpec {
        name: "scopes",
        deleted: false,
        columns: vec![ColumnSpec::Length {
            column: "name",
            buckets: &LENGTH_BUCKETS,
        }],
    };
    let tags = TableSpec {
        name: "tags",
        deleted: false,
        columns: vec![],
    };
    let assignees = TableSpec {
        name: "assignees",
        deleted: false,
        columns: vec![],
    };
    let documents = TableSpec {
        name: "documents",
        deleted: true,
        columns: vec![
            ColumnSpec::Enum {
                column: "kind",
                values: as_strings(DocumentKind::ALL, DocumentKind::as_str),
            },
            ColumnSpec::Enum {
                column: "status",
                values: as_strings(DocumentStatus::ALL, DocumentStatus::as_str),
            },
            ColumnSpec::Length {
                column: "title",
                buckets: &LENGTH_BUCKETS,
            },
            ColumnSpec::Length {
                column: "body",
                buckets: &LENGTH_BUCKETS,
            },
            ColumnSpec::Nulls("source_file"),
        ],
    };
    let plans = TableSpec {
        name: "plans",
        deleted: true,
        columns: vec![
            ColumnSpec::Enum {
                column: "status",
                values: as_strings(PlanStatus::ALL, PlanStatus::as_str),
            },
            ColumnSpec::Length {
                column: "name",
                buckets: &LENGTH_BUCKETS,
            },
            ColumnSpec::Nulls("closed_at"),
        ],
    };
    let plan_notes = TableSpec {
        name: "plan_notes",
        deleted: true,
        columns: vec![ColumnSpec::Length {
            column: "body",
            buckets: &LENGTH_BUCKETS,
        }],
    };
    let comments = TableSpec {
        name: "task_comments",
        deleted: true,
        columns: vec![ColumnSpec::Length {
            column: "body",
            buckets: &LENGTH_BUCKETS,
        }],
    };
    let attachments = TableSpec {
        name: "task_attachments",
        deleted: true,
        columns: vec![],
    };
    let revisions = TableSpec {
        name: "task_revisions",
        deleted: false,
        columns: vec![ColumnSpec::Length {
            column: "body",
            buckets: &LENGTH_BUCKETS,
        }],
    };
    let text_revisions = TableSpec {
        name: "text_revisions",
        deleted: false,
        columns: vec![ColumnSpec::Length {
            column: "body",
            buckets: &LENGTH_BUCKETS,
        }],
    };
    let plain = [
        "task_tags",
        "task_links",
        "plan_positions",
        "plan_documents",
        "activity",
        "task_move_history",
        "webhook_tokens",
    ];
    let mut tables = vec![
        tasks,
        projects,
        scopes,
        tags,
        assignees,
        documents,
        plans,
        plan_notes,
        comments,
        attachments,
        revisions,
        text_revisions,
    ];
    tables.extend(plain.iter().map(|name| TableSpec {
        name,
        deleted: false,
        columns: vec![],
    }));

    let relations = vec![
        RelationSpec {
            name: "tasks.is_epic",
            table: "tasks",
            column: None,
            flag: Some("is_epic"),
        },
        RelationSpec {
            name: "tasks.epic_id",
            table: "tasks",
            column: Some("epic_id"),
            flag: None,
        },
        RelationSpec {
            name: "tasks.scope_id",
            table: "tasks",
            column: Some("scope_id"),
            flag: None,
        },
        RelationSpec {
            name: "tasks.assignee",
            table: "tasks",
            column: Some("assignee"),
            flag: None,
        },
        RelationSpec {
            name: "task_tags",
            table: "task_tags",
            column: None,
            flag: None,
        },
        RelationSpec {
            name: "task_links",
            table: "task_links",
            column: None,
            flag: None,
        },
        RelationSpec {
            name: "plan_positions",
            table: "plan_positions",
            column: None,
            flag: None,
        },
        RelationSpec {
            name: "plan_documents",
            table: "plan_documents",
            column: None,
            flag: None,
        },
        RelationSpec {
            name: "task_attachments",
            table: "task_attachments",
            column: None,
            flag: None,
        },
        RelationSpec {
            name: "task_comments",
            table: "task_comments",
            column: None,
            flag: None,
        },
        RelationSpec {
            name: "documents.project_id",
            table: "documents",
            column: None,
            flag: None,
        },
        RelationSpec {
            name: "scopes.project_id",
            table: "scopes",
            column: None,
            flag: None,
        },
    ];
    (tables, relations)
}

fn push_name(query: &mut QueryBuilder<sqlx::Sqlite>, name: &str) {
    query.push('"').push(name).push('"');
}

fn push_where(query: &mut QueryBuilder<sqlx::Sqlite>, deleted: bool) {
    query.push(" WHERE ");
    if deleted {
        query.push("deleted_at IS NULL AND ");
    }
}

async fn count_rows(conn: &mut SqliteConnection, table: &str) -> Result<i64> {
    let mut query = QueryBuilder::new("SELECT COUNT(*) FROM ");
    push_name(&mut query, table);
    Ok(query.build_query_scalar().fetch_one(&mut *conn).await?)
}

async fn count_deleted(conn: &mut SqliteConnection, table: &str) -> Result<i64> {
    let mut query = QueryBuilder::new("SELECT COUNT(*) FROM ");
    push_name(&mut query, table);
    query.push(" WHERE deleted_at IS NOT NULL");
    Ok(query.build_query_scalar().fetch_one(&mut *conn).await?)
}

async fn count_nulls(
    conn: &mut SqliteConnection,
    table: &str,
    column: &str,
    deleted: bool,
) -> Result<i64> {
    let mut query = QueryBuilder::new("SELECT COUNT(*) FROM ");
    push_name(&mut query, table);
    push_where(&mut query, deleted);
    push_name(&mut query, column);
    query.push(" IS NULL");
    Ok(query.build_query_scalar().fetch_one(&mut *conn).await?)
}

async fn count_value(
    conn: &mut SqliteConnection,
    table: &str,
    column: &str,
    value: &str,
    deleted: bool,
) -> Result<i64> {
    let mut query = QueryBuilder::new("SELECT COUNT(*) FROM ");
    push_name(&mut query, table);
    push_where(&mut query, deleted);
    push_name(&mut query, column);
    query.push(" = ").push_bind(value);
    Ok(query.build_query_scalar().fetch_one(&mut *conn).await?)
}

async fn count_length(
    conn: &mut SqliteConnection,
    table: &str,
    column: &str,
    lower: i64,
    upper: Option<i64>,
    deleted: bool,
) -> Result<i64> {
    let mut query = QueryBuilder::new("SELECT COUNT(*) FROM ");
    push_name(&mut query, table);
    push_where(&mut query, deleted);
    push_name(&mut query, column);
    query.push(" IS NOT NULL AND length(");
    push_name(&mut query, column);
    query.push(") > ").push_bind(lower);
    if let Some(upper) = upper {
        query.push(" AND length(");
        push_name(&mut query, column);
        query.push(") <= ").push_bind(upper);
    }
    Ok(query.build_query_scalar().fetch_one(&mut *conn).await?)
}

async fn count_relation(
    conn: &mut SqliteConnection,
    table: &str,
    column: Option<&'static str>,
    flag: Option<&'static str>,
) -> Result<i64> {
    match (column, flag) {
        (Some(column), None) => {
            let mut query = QueryBuilder::new("SELECT COUNT(*) FROM ");
            push_name(&mut query, table);
            query.push(" WHERE ");
            push_name(&mut query, column);
            query.push(" IS NOT NULL");
            Ok(query.build_query_scalar().fetch_one(&mut *conn).await?)
        }
        (None, Some(flag)) => {
            let mut query = QueryBuilder::new("SELECT COUNT(*) FROM ");
            push_name(&mut query, table);
            query.push(" WHERE ");
            push_name(&mut query, flag);
            query.push(" = ").push_bind(1_i64);
            Ok(query.build_query_scalar().fetch_one(&mut *conn).await?)
        }
        _ => count_rows(conn, table).await,
    }
}

pub async fn data_shape(mut sql: impl Sql) -> Result<DataShape> {
    let mut conn = sql.conn().await?;
    let (tables, relations) = spec();
    let mut facts = Vec::new();
    for table in &tables {
        let rows = count_rows(&mut conn, table.name).await?;
        if rows > 0 {
            facts.push(ShapeFact::Rows {
                table: table.name.to_string(),
                count: rows,
            });
        }
        if table.deleted {
            let deleted = count_deleted(&mut conn, table.name).await?;
            if deleted > 0 {
                facts.push(ShapeFact::Deleted {
                    table: table.name.to_string(),
                    count: deleted,
                });
            }
        }
        for column in &table.columns {
            match column {
                ColumnSpec::Nulls(name) => {
                    let count = count_nulls(&mut conn, table.name, name, table.deleted).await?;
                    if count >= MIN_GROUP {
                        facts.push(ShapeFact::Nulls {
                            table: table.name.to_string(),
                            column: (*name).to_string(),
                            count,
                        });
                    }
                }
                ColumnSpec::Length { column, buckets } => {
                    facts.push(ShapeFact::Buckets {
                        table: table.name.to_string(),
                        column: (*column).to_string(),
                        upper_bounds: buckets.to_vec(),
                    });
                    for (index, upper) in buckets.iter().enumerate() {
                        let lower = if index == 0 {
                            0
                        } else {
                            buckets[index - 1].expect("earlier bucket is bounded")
                        };
                        let count = count_length(
                            &mut conn,
                            table.name,
                            column,
                            lower,
                            *upper,
                            table.deleted,
                        )
                        .await?;
                        if count >= MIN_GROUP {
                            facts.push(ShapeFact::Length {
                                table: table.name.to_string(),
                                column: (*column).to_string(),
                                max: *upper,
                                count,
                            });
                        }
                    }
                }
                ColumnSpec::Enum { column, values } => {
                    facts.push(ShapeFact::Domain {
                        table: table.name.to_string(),
                        column: (*column).to_string(),
                        values: values.iter().map(|value| (*value).to_string()).collect(),
                    });
                    for value in values {
                        let count =
                            count_value(&mut conn, table.name, column, value, table.deleted)
                                .await?;
                        if count >= MIN_GROUP {
                            facts.push(ShapeFact::Value {
                                table: table.name.to_string(),
                                column: (*column).to_string(),
                                value: (*value).to_string(),
                                count,
                            });
                        }
                    }
                }
            }
        }
    }
    for relation in &relations {
        let count =
            count_relation(&mut conn, relation.table, relation.column, relation.flag).await?;
        if count > 0 {
            facts.push(ShapeFact::Relation {
                name: relation.name.to_string(),
                count,
            });
        }
    }
    facts.retain(|fact| {
        matches!(fact, ShapeFact::Domain { .. } | ShapeFact::Buckets { .. })
            || (fact.count() > 0 && (!fact.is_frequency() || fact.count() >= MIN_GROUP))
    });
    Ok(DataShape {
        version: 1,
        min_group: MIN_GROUP,
        facts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Db;
    use sqlx::query;

    async fn database() -> Db {
        let db = Db::open(":memory:").await.expect("open");
        db.migrate().await.expect("migrate");
        query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('p', 'PRJ', 'Project', '2026-01-01T00:00:00.000Z')")
            .execute(db.pool())
            .await
            .expect("project");
        for index in 0..12 {
            let status = if index < 7 { "done" } else { "open" };
            query("INSERT INTO tasks (id, project_id, number, title, description, status, priority, created_at, updated_at) VALUES (?, 'p', ?, ?, ?, ?, 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')")
                .bind(format!("t{index}"))
                .bind(index)
                .bind("a very private title")
                .bind("")
                .bind(status)
                .execute(db.pool())
                .await
                .expect("task");
        }
        db
    }

    #[tokio::test]
    async fn shape_has_only_counts_and_code_defined_values() {
        let db = database().await;
        let shape = data_shape(&db).await.expect("shape");
        let json = serde_json::to_string(&shape).expect("json");
        assert!(!json.contains("a very private title"));
        assert!(!json.contains("Project"));
        assert!(!json.contains("t0"));
        assert_eq!(shape.min_group, MIN_GROUP);
        assert!(shape.facts.iter().any(|fact| fact
            == &ShapeFact::Rows {
                table: "tasks".to_string(),
                count: 12
            }));
    }

    #[tokio::test]
    async fn shape_suppresses_small_frequency_groups() {
        let db = database().await;
        let shape = data_shape(&db).await.expect("shape");
        let values: Vec<_> = shape
            .facts
            .iter()
            .filter_map(|fact| match fact {
                ShapeFact::Value { value, count, .. } => Some((value.as_str(), *count)),
                _ => None,
            })
            .collect();
        assert!(values.contains(&("done", 7)));
        assert!(values.contains(&("open", 5)));
        assert!(!values.iter().any(|(value, _)| *value == "backlog"));
        for fact in &shape.facts {
            if fact.is_frequency() {
                assert!(fact.count() >= MIN_GROUP);
            }
        }
    }
}
