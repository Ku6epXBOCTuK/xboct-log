use std::sync::LazyLock;

use regex::Regex;
use sqlx::query_scalar;

use crate::ids::{HumanRef, ProjectId, RefKind};
use crate::{Result, Sql};

pub use crate::ids::{StableRef, StableTarget};

const TASK_KEY_SQL: &str = "SELECT (SELECT key FROM task_keys WHERE task_id = t.id) FROM tasks t
 WHERE t.project_id = ? COLLATE NOCASE AND t.number = ? AND t.deleted_at IS NULL LIMIT 1";
const DOCUMENT_KEY_SQL: &str =
    "SELECT (SELECT key FROM document_keys WHERE document_id = d.id) FROM documents d
 WHERE d.project_id = ? COLLATE NOCASE AND d.number = ? AND d.deleted_at IS NULL LIMIT 1";

impl StableTarget {
    pub async fn resolve_task_key(&self, mut sql: impl Sql) -> Result<Option<String>> {
        let mut conn = sql.conn().await?;
        query_scalar::<_, String>(TASK_KEY_SQL)
            .bind(self.project_id().as_str())
            .bind(self.number().get())
            .fetch_optional(&mut *conn)
            .await
            .map_err(Into::into)
    }

    pub async fn resolve_document_key(&self, mut sql: impl Sql) -> Result<Option<String>> {
        let mut conn = sql.conn().await?;
        query_scalar::<_, String>(DOCUMENT_KEY_SQL)
            .bind(self.project_id().as_str())
            .bind(self.number().get())
            .fetch_optional(&mut *conn)
            .await
            .map_err(Into::into)
    }
}

static REF_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z0-9]+(?:-[A-Za-z0-9]+)+").expect("a valid reference token pattern")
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

async fn resolve_human_ref(mut sql: impl Sql, reference: &HumanRef) -> Result<Option<StableRef>> {
    let mut conn = sql.conn().await?;
    let project_id: Option<String> =
        query_scalar("SELECT id FROM projects WHERE prefix = ? COLLATE NOCASE LIMIT 1")
            .bind(reference.prefix().as_str())
            .fetch_optional(&mut *conn)
            .await?;
    let Some(project_id) = project_id else {
        return Ok(None);
    };
    let exists = match reference.kind() {
        RefKind::Task => {
            query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM tasks WHERE project_id = ? AND number = ? AND deleted_at IS NULL",
            )
            .bind(&project_id)
            .bind(reference.number().get())
            .fetch_one(&mut *conn)
            .await?
                > 0
        }
        RefKind::Document => {
            query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM documents WHERE project_id = ? AND number = ? AND deleted_at IS NULL",
            )
            .bind(&project_id)
            .bind(reference.number().get())
            .fetch_one(&mut *conn)
            .await?
                > 0
        }
    };
    if !exists {
        return Ok(None);
    }
    let target = StableTarget::new(ProjectId::new(project_id), reference.number());
    Ok(Some(match reference.kind() {
        RefKind::Task => StableRef::Task(target),
        RefKind::Document => StableRef::Document(target),
    }))
}

async fn linkify_line(mut sql: impl Sql, line: &str) -> Result<String> {
    let mut conn = sql.conn().await?;
    let ranges = excluded_ranges(line);
    let mut result = String::with_capacity(line.len());
    let mut cursor = 0;
    for token in REF_TOKEN.find_iter(line) {
        if in_ranges(&ranges, token.start(), token.end())
            || !boundary_ok(line, token.start(), token.end())
        {
            continue;
        }
        let Some(reference) = HumanRef::parse(token.as_str()) else {
            continue;
        };
        let Some(stable) = resolve_human_ref(&mut *conn, &reference).await? else {
            continue;
        };
        result.push_str(&line[cursor..token.start()]);
        result.push('[');
        result.push_str(token.as_str());
        result.push_str("](");
        result.push_str(&stable.uri());
        result.push(')');
        cursor = token.end();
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
        let task = StableRef::parse("xboctlog://task/9779173A/7").expect("task uri");
        match &task {
            StableRef::Task(target) => {
                assert_eq!(target.project_id().as_str(), "9779173A");
                assert_eq!(target.number().get(), 7);
                assert_eq!(target.task_id(), "9779173A-7");
            }
            StableRef::Document(_) => panic!("expected a task"),
        }
        assert_eq!(task.uri(), "xboctlog://task/9779173A/7");
        assert!(StableRef::parse("xboctlog://document/9779173A-DOC-1").is_none());
        let document = StableRef::parse("xboctlog://document/9779173A/1").expect("document uri");
        match &document {
            StableRef::Document(target) => {
                assert_eq!(target.document_id(), "9779173A-DOC-1");
            }
            StableRef::Task(_) => panic!("expected a document"),
        }
        assert_eq!(document.uri(), "xboctlog://document/9779173A/1");
        assert!(matches!(
            StableRef::parse("9779173A-DOC-1"),
            Some(StableRef::Document(_))
        ));
        assert!(StableRef::parse("LOG-1").is_none());
        assert!(StableRef::parse("https://example.com/task/9779173A/7").is_none());
        assert!(StableRef::parse("xboctlog://task/9779173A/0").is_none());
        assert!(StableRef::parse("xboctlog://task/9779173A/9223372036854775808").is_none());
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

        let text = "see LOG-1, log-1, LOG-99999999999999999999, LOG-9223372036854775808, LOG-9223372036854775807 and LOG-0.\n`LOG-1`\n```\nLOG-1\n```\n[LOG-1](https://example.com)\nFOO-1";
        let linked = linkify_stable_refs(&db, text).await.expect("linkify");
        assert_eq!(
            linked,
            "see [LOG-1](xboctlog://task/9779173A/1), [log-1](xboctlog://task/9779173A/1), LOG-99999999999999999999, LOG-9223372036854775808, LOG-9223372036854775807 and LOG-0.\n`LOG-1`\n```\nLOG-1\n```\n[LOG-1](https://example.com)\nFOO-1"
        );
    }
}
