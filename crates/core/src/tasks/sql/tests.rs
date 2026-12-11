use super::*;
use serde_json::json;

fn task() -> Task {
    Task {
        id: TaskKey::new("LOG-1"),
        project_id: ProjectId::new("log"),
        number: Seq::new(1),
        title: "Title".to_owned(),
        description: Some("Body".to_owned()),
        status: Status::Open,
        priority: Priority::Medium,
        is_epic: false,
        epic_id: None,
        scope_id: None,
        code_path: None,
        code_symbol: None,
        tags: Vec::new(),
        estimate: None,
        assignee: None,
        due_at: None,
        attachments_count: 2,
        created_at: "2026-01-01T00:00:00Z".to_owned(),
        updated_at: "2026-01-01T00:00:00Z".to_owned(),
        closed_at: None,
        closed_reason: None,
        blocked_reason: None,
        deleted_at: None,
        project_name: None,
        scope_name: None,
        short_description: Some("Body".to_owned()),
        blocked_by: Vec::new(),
        blocks: Vec::new(),
        relates_to: Vec::new(),
        duplicates: Vec::new(),
        duplicated_by: Vec::new(),
        children_counts: None,
        plan_ids: Vec::new(),
        plan_names: None,
    }
}

#[test]
fn description_preview_collapses_blank_lines() {
    let preview = description_preview("## Цель\n\nСнять   налог\n\nна тесты", 40);
    assert_eq!(preview, "Цель Снять налог на тесты");
}

#[test]
fn csv_and_array_selections_normalize_to_the_same_fields() {
    let csv = parse_fields(Some(&FieldSelection::Csv(
        "title, status, title".to_owned(),
    )));
    let list = parse_fields(Some(&FieldSelection::List(vec![
        "title".to_owned(),
        "status".to_owned(),
    ])));
    assert_eq!(csv, list);
    assert_eq!(csv, Some(vec!["title".to_owned(), "status".to_owned()]));
}

#[test]
fn projected_items_keep_identity_and_requested_data() {
    let value = serde_json::to_value(pick_fields(task(), Some(&["title".to_owned()]))).unwrap();
    assert_eq!(value["id"], json!("LOG-1"));
    assert_eq!(value["project_id"], json!("log"));
    assert_eq!(value["number"], json!(1));
    assert_eq!(value["title"], json!("Title"));
    assert!(value.get("status").is_none());
    assert!(value.get("description").is_none());
}

#[test]
fn unrecognized_fields_return_the_whole_task() {
    let full = serde_json::to_value(pick_fields(task(), None)).unwrap();
    let unknown = serde_json::to_value(pick_fields(task(), Some(&["bogus".to_owned()]))).unwrap();
    assert_eq!(full, unknown);
    assert_eq!(full["status"], json!("open"));
    assert_eq!(full["description"], json!("Body"));
}

#[tokio::test]
async fn task_search_finds_word_forms_typos_and_comment_text() {
    use crate::{
        CommentId,
        tasks::comments::{add_comment, delete_comment},
    };

    let db = Db::open(":memory:").await.expect("open");
    db.migrate().await.expect("migrate");
    sqlx::query(
        "INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')",
    )
    .execute(db.pool())
    .await
    .expect("project");
    sqlx::query(
        "INSERT INTO tags (name, created_at) VALUES ('under_score', '2026-01-01T00:00:00.000Z')",
    )
    .execute(db.pool())
    .await
    .expect("tag");
    fn filters(value: serde_json::Value) -> TaskFilters {
        serde_json::from_value(value).expect("filters")
    }

    for (number, title, code_path, tagged) in [
        (1, "100% done", Some("docs/100%.md"), false),
        (2, "a_b done", Some("docs/a_b.md"), true),
        (3, "100x done", None, false),
    ] {
        let key = format!("LOG-{number}");
        sqlx::query(
            "INSERT INTO tasks (id, project_id, number, title, description, status, priority, is_epic, code_path, created_at, updated_at)
             VALUES (?, 'log', ?, ?, 'body', 'open', 'medium', 0, ?, '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .bind(&key)
        .bind(number)
        .bind(title)
        .bind(code_path)
        .execute(db.pool())
        .await
        .expect("task");
        if tagged {
            sqlx::query("INSERT INTO task_tags (task_id, tag) VALUES (?, 'under_score')")
                .bind(&key)
                .execute(db.pool())
                .await
                .expect("task tag");
        }
    }
    add_comment(&db, &TaskKey::new("LOG-2"), "Port the tasks module")
        .await
        .expect("comment");
    let key = TaskKey::new("LOG-3");
    let comment = add_comment(&db, &key, "The quick brown fox")
        .await
        .expect("comment");

    for (term, expected) in [
        ("a_b", "LOG-2"),
        ("under_score", "LOG-2"),
        ("porter", "LOG-2"),
        ("quik", "LOG-3"),
        ("brown", "LOG-3"),
    ] {
        let found = list_tasks(&db, &filters(json!({ "q": term })))
            .await
            .expect("q search");
        let first = found.items.first().expect(term);
        assert_eq!(
            serde_json::to_value(first).unwrap()["id"],
            json!(expected),
            "term {term}"
        );
    }

    let titled = list_tasks(&db, &filters(json!({ "title": "100%" })))
        .await
        .expect("title search");
    assert_eq!(titled.total, 1);
    assert_eq!(
        serde_json::to_value(&titled.items[0]).unwrap()["id"],
        json!("LOG-1")
    );

    let sources = list_tasks(&db, &filters(json!({ "code_path": "a_b" })))
        .await
        .expect("code path search");
    assert_eq!(sources.total, 1);
    assert_eq!(
        serde_json::to_value(&sources.items[0]).unwrap()["id"],
        json!("LOG-2")
    );

    delete_comment(
        &db,
        &CommentId::parse(comment.id.as_str()).expect("comment id"),
    )
    .await
    .expect("delete comment");
    let after_delete = list_tasks(&db, &filters(json!({ "q": "brown" })))
        .await
        .expect("q search");
    assert_eq!(after_delete.total, 0);

    let short = list_tasks(&db, &filters(json!({ "q": "ab" })))
        .await
        .expect_err("short term");
    assert_eq!(short.kind(), crate::AppErrorKind::Validation);
}

#[tokio::test]
async fn task_search_index_follows_task_and_tag_writes() {
    let db = Db::open(":memory:").await.expect("open");
    db.migrate().await.expect("migrate");
    sqlx::query(
        "INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')",
    )
    .execute(db.pool())
    .await
    .expect("project");
    sqlx::query(
        "INSERT INTO tasks (id, project_id, number, title, description, status, priority, is_epic, created_at, updated_at)
         VALUES ('LOG-1', 'log', 1, 'Alpha task', 'first body', 'open', 'medium', 0, '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
    )
    .execute(db.pool())
    .await
    .expect("task");
    async fn total(db: &Db, term: &str) -> i64 {
        let filters: TaskFilters = serde_json::from_value(json!({ "q": term })).expect("filters");
        list_tasks(db, &filters).await.expect("list").total
    }

    assert_eq!(total(&db, "alpha").await, 1);
    sqlx::query("UPDATE tasks SET title = 'Beta task' WHERE id = 'LOG-1'")
        .execute(db.pool())
        .await
        .expect("rename");
    assert_eq!(total(&db, "alpha").await, 0);
    assert_eq!(total(&db, "beta").await, 1);

    sqlx::query("INSERT INTO tags (name, created_at) VALUES ('gamma', '2026-01-01T00:00:00.000Z')")
        .execute(db.pool())
        .await
        .expect("tag");
    sqlx::query("INSERT INTO task_tags (task_id, tag) VALUES ('LOG-1', 'gamma')")
        .execute(db.pool())
        .await
        .expect("task tag");
    assert_eq!(total(&db, "gamma").await, 1);
    sqlx::query("DELETE FROM task_tags WHERE task_id = 'LOG-1'")
        .execute(db.pool())
        .await
        .expect("untag");
    assert_eq!(total(&db, "gamma").await, 0);
}

#[tokio::test]
async fn task_search_ignores_tasks_that_share_only_one_trigram() {
    let db = Db::open(":memory:").await.expect("open");
    db.migrate().await.expect("migrate");
    sqlx::query(
        "INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')",
    )
    .execute(db.pool())
    .await
    .expect("project");
    for (number, title) in [(1, "Опечатки в поиске"), (2, "чат атк")] {
        sqlx::query(
            "INSERT INTO tasks (id, project_id, number, title, description, status, priority, is_epic, created_at, updated_at)
             VALUES (?, 'log', ?, ?, 'body', 'open', 'medium', 0, '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .bind(format!("LOG-{number}"))
        .bind(number)
        .bind(title)
        .execute(db.pool())
        .await
        .expect("task");
    }

    let filters: TaskFilters = serde_json::from_value(json!({ "q": "опечатки" })).expect("filters");
    let page = list_tasks(&db, &filters).await.expect("list");
    assert_eq!(page.total, 1);
    assert_eq!(
        serde_json::to_value(&page.items[0]).unwrap()["id"],
        json!("LOG-1")
    );
}

#[tokio::test]
async fn task_search_query_uses_the_fts_index() {
    let db = Db::open(":memory:").await.expect("open");
    db.migrate().await.expect("migrate");
    let expression = SearchQuery::from_str("port")
        .expect("query")
        .match_expression()
        .expect("expression");
    let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "EXPLAIN QUERY PLAN SELECT tasks.rowid FROM tasks
         JOIN task_search_fts ON task_search_fts.rowid = tasks.rowid
         WHERE task_search_fts MATCH ?",
    )
    .bind(expression)
    .fetch_all(db.pool())
    .await
    .expect("plan");
    assert!(
        plan.iter().any(|row| row.3.contains("task_search_fts")),
        "{plan:?}"
    );
}
