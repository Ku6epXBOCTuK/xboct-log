use std::sync::LazyLock;

use regex::Regex;
use sqlx::query_scalar;

use crate::{Result, Sql};

const SCHEME: &str = "xboctlog";
const TASK_KEY_SQL: &str = "SELECT (SELECT key FROM task_keys WHERE task_id = t.id) FROM tasks t
 WHERE t.project_id = ? COLLATE NOCASE AND t.number = ? AND t.deleted_at IS NULL LIMIT 1";
const DOCUMENT_KEY_SQL: &str =
    "SELECT (SELECT key FROM document_keys WHERE document_id = d.id) FROM documents d
 WHERE d.project_id = ? COLLATE NOCASE AND d.number = ? AND d.deleted_at IS NULL LIMIT 1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StableTarget {
    pub project_id: String,
    pub number: i64,
}

impl StableTarget {
    pub fn task_id(&self) -> String {
        format!("{}-{}", self.project_id, self.number)
    }

    pub fn document_id(&self) -> String {
        format!("{}-DOC-{}", self.project_id, self.number)
    }

    pub async fn resolve_task_key(&self, mut sql: impl Sql) -> Result<Option<String>> {
        let mut conn = sql.conn().await?;
        query_scalar::<_, String>(TASK_KEY_SQL)
            .bind(&self.project_id)
            .bind(self.number)
            .fetch_optional(&mut *conn)
            .await
            .map_err(Into::into)
    }

    pub async fn resolve_document_key(&self, mut sql: impl Sql) -> Result<Option<String>> {
        let mut conn = sql.conn().await?;
        query_scalar::<_, String>(DOCUMENT_KEY_SQL)
            .bind(&self.project_id)
            .bind(self.number)
            .fetch_optional(&mut *conn)
            .await
            .map_err(Into::into)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StableRef {
    Task(StableTarget),
    Document(StableTarget),
}

impl StableRef {
    pub fn parse(value: &str) -> Option<Self> {
        Self::parse_uri(value).or_else(|| Self::parse_id(value))
    }

    fn parse_uri(value: &str) -> Option<Self> {
        let (scheme, rest) = value.trim().split_once("://")?;
        if !scheme.eq_ignore_ascii_case(SCHEME) {
            return None;
        }
        let (kind, rest) = rest.split_once('/')?;
        let (project_id, number) = rest.rsplit_once('/')?;
        if !is_project_id(project_id) {
            return None;
        }
        let target = StableTarget {
            project_id: project_id.to_owned(),
            number: parse_number(number)?,
        };
        if kind.eq_ignore_ascii_case("task") {
            Some(Self::Task(target))
        } else if kind.eq_ignore_ascii_case("document") {
            Some(Self::Document(target))
        } else {
            None
        }
    }

    fn parse_id(value: &str) -> Option<Self> {
        let (head, number) = value.trim().rsplit_once('-')?;
        let number = parse_number(number)?;
        let (project_id, document) = match head.rsplit_once('-') {
            Some((project_id, marker)) if marker.eq_ignore_ascii_case("DOC") => (project_id, true),
            Some(_) => return None,
            None => (head, false),
        };
        if !is_project_id(project_id) {
            return None;
        }
        let target = StableTarget {
            project_id: project_id.to_owned(),
            number,
        };
        Some(if document {
            Self::Document(target)
        } else {
            Self::Task(target)
        })
    }

    pub fn uri(&self) -> String {
        match self {
            Self::Task(target) => {
                format!("{SCHEME}://task/{}/{}", target.project_id, target.number)
            }
            Self::Document(target) => format!(
                "{SCHEME}://document/{}/{}",
                target.project_id, target.number
            ),
        }
    }
}

fn is_project_id(value: &str) -> bool {
    (value.len() == 8 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
        || value.eq_ignore_ascii_case("inbox")
}

fn parse_number(value: &str) -> Option<i64> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse::<i64>().ok().filter(|number| *number > 0)
}

static PREFIX_REF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([A-Za-z0-9]{1,6})(?:-ARCH([1-9][0-9]*))?(-DOC)?-([0-9]+)").unwrap()
});

fn excluded_ranges(line: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'`' {
            let start = index;
            while index < bytes.len() && bytes[index] == b'`' {
                index += 1;
            }
            let fence = &line[start..index];
            if let Some(relative) = line[index..].find(fence) {
                let end = index + relative + fence.len();
                ranges.push((start, end));
                index = end;
                continue;
            }
            continue;
        }
        let bracket = if bytes[index] == b'!' && bytes.get(index + 1) == Some(&b'[') {
            index + 1
        } else if bytes[index] == b'[' {
            index
        } else {
            index += 1;
            continue;
        };
        if let Some(relative) = line[bracket..].find("](") {
            let target = bracket + relative + 2;
            if let Some(close) = line[target..].find(')') {
                let end = target + close + 1;
                ranges.push((bracket, end));
                index = end;
                continue;
            }
        }
        index += 1;
    }
    ranges
}

fn in_ranges(ranges: &[(usize, usize)], start: usize, end: usize) -> bool {
    ranges.iter().any(|(from, to)| start < *to && end > *from)
}

fn boundary_ok(line: &str, start: usize, end: usize) -> bool {
    let before = line[..start].chars().next_back();
    let after = line[end..].chars().next();
    let forbidden = |character: char| character.is_ascii_alphanumeric() || character == '-';
    before.is_none_or(|character| !forbidden(character))
        && after.is_none_or(|character| !forbidden(character))
}

enum PrefixRef {
    Task { prefix: String, number: i64 },
    Document { prefix: String, number: i64 },
}

impl PrefixRef {
    async fn resolve(&self, mut sql: impl Sql) -> Result<Option<StableRef>> {
        let (prefix, number) = match self {
            Self::Task { prefix, number } | Self::Document { prefix, number } => (prefix, *number),
        };
        let mut conn = sql.conn().await?;
        let project_id: Option<String> =
            query_scalar("SELECT id FROM projects WHERE prefix = ? COLLATE NOCASE LIMIT 1")
                .bind(prefix)
                .fetch_optional(&mut *conn)
                .await?;
        let Some(project_id) = project_id else {
            return Ok(None);
        };
        let exists = match self {
            Self::Task { .. } => {
                query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM tasks WHERE project_id = ? AND number = ? AND deleted_at IS NULL",
                )
                .bind(&project_id)
                .bind(number)
                .fetch_one(&mut *conn)
                .await?
                    > 0
            }
            Self::Document { .. } => {
                query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM documents WHERE project_id = ? AND number = ? AND deleted_at IS NULL",
                )
                .bind(&project_id)
                .bind(number)
                .fetch_one(&mut *conn)
                .await?
                    > 0
            }
        };
        let reference = match self {
            Self::Task { .. } => StableRef::Task(StableTarget {
                project_id: project_id.clone(),
                number,
            }),
            Self::Document { .. } => StableRef::Document(StableTarget { project_id, number }),
        };
        Ok(exists.then_some(reference))
    }
}

async fn linkify_line(mut sql: impl Sql, line: &str) -> Result<String> {
    let mut conn = sql.conn().await?;
    let ranges = excluded_ranges(line);
    let mut result = String::with_capacity(line.len());
    let mut cursor = 0;
    for captures in PREFIX_REF.captures_iter(line) {
        let whole = captures.get(0).expect("the whole match is present");
        if in_ranges(&ranges, whole.start(), whole.end())
            || !boundary_ok(line, whole.start(), whole.end())
        {
            continue;
        }
        let prefix = captures
            .get(1)
            .expect("prefix is present")
            .as_str()
            .to_uppercase();
        let archive = captures
            .get(2)
            .map(|value| format!("-ARCH{}", value.as_str()))
            .unwrap_or_default();
        let document = captures.get(3).is_some();
        let number = captures
            .get(4)
            .expect("number is present")
            .as_str()
            .parse::<i64>()
            .expect("the regex only matches digits");
        let prefix = format!("{prefix}{archive}");
        let reference = if document {
            PrefixRef::Document { prefix, number }
        } else {
            PrefixRef::Task { prefix, number }
        };
        let Some(reference) = reference.resolve(&mut *conn).await? else {
            continue;
        };
        result.push_str(&line[cursor..whole.start()]);
        result.push('[');
        result.push_str(whole.as_str());
        result.push_str("](");
        result.push_str(&reference.uri());
        result.push(')');
        cursor = whole.end();
    }
    result.push_str(&line[cursor..]);
    Ok(result)
}

pub async fn linkify_stable_refs(mut sql: impl Sql, text: &str) -> Result<String> {
    let mut conn = sql.conn().await?;
    let mut result = String::with_capacity(text.len());
    let mut in_fence = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            result.push_str(line);
            continue;
        }
        if in_fence {
            result.push_str(line);
            continue;
        }
        result.push_str(&linkify_line(&mut *conn, line).await?);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Db;

    async fn database() -> Db {
        let db = Db::open(":memory:").await.expect("open");
        db.migrate().await.expect("migrate");
        db
    }

    #[test]
    fn parses_stable_uris_and_ids() {
        let task = StableRef::parse_uri("xboctlog://task/9779173A/7").expect("task uri");
        let expected_task = StableTarget {
            project_id: "9779173A".to_owned(),
            number: 7,
        };
        assert_eq!(task, StableRef::Task(expected_task.clone()));
        assert_eq!(task.uri(), "xboctlog://task/9779173A/7");
        assert_eq!(expected_task.task_id(), "9779173A-7");
        assert!(StableRef::parse_uri("xboctlog://document/9779173A-DOC-1").is_none());
        let document =
            StableRef::parse_uri("xboctlog://document/9779173A/1").expect("document uri");
        let expected_document = StableTarget {
            project_id: "9779173A".to_owned(),
            number: 1,
        };
        assert_eq!(document, StableRef::Document(expected_document.clone()));
        assert_eq!(expected_document.document_id(), "9779173A-DOC-1");
        assert!(matches!(
            StableRef::parse_id("9779173A-DOC-1"),
            Some(StableRef::Document(_))
        ));
        assert!(StableRef::parse_id("LOG-1").is_none());
        assert!(StableRef::parse("https://example.com/task/9779173A/7").is_none());
        assert!(StableRef::parse("xboctlog://task/9779173A/0").is_none());
    }

    #[tokio::test]
    async fn linkifies_prefix_references_and_keeps_code_intact() {
        let db = database().await;
        sqlx::query("INSERT INTO projects (id, name, slug, prefix, created_at) VALUES ('9779173A', 'P', 'p', 'LOG', '2026-01-01T00:00:00.000Z')")
            .execute(db.pool())
            .await
            .expect("project");
        sqlx::query("INSERT INTO tasks (id, project_id, number, title, description, status, priority, created_at, updated_at) VALUES ('task-1', '9779173A', 1, 'One', '', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')")
            .execute(db.pool())
            .await
            .expect("task");

        let text =
            "see LOG-1 and log-1.\n`LOG-1`\n```\nLOG-1\n```\n[LOG-1](https://example.com)\nFOO-1";
        let linked = linkify_stable_refs(&db, text).await.expect("linkify");
        assert_eq!(
            linked,
            "see [LOG-1](xboctlog://task/9779173A/1) and [log-1](xboctlog://task/9779173A/1).\n`LOG-1`\n```\nLOG-1\n```\n[LOG-1](https://example.com)\nFOO-1"
        );
    }
}
