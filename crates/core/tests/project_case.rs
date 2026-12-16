use serde_json::{Value, json};
use xboct_log_core::{
    ActivitySearch, AppErrorKind, Db, DocumentKind, DocumentQuery, NewTask, ProjectId, TagQuery,
    TaskFilters, create_document, create_project, create_scope, create_task, ensure_tag,
    get_project, list_scopes, list_tags, list_tasks, project_details, query_documents,
    search_activity,
};

async fn database() -> Db {
    let db = Db::open(":memory:").await.expect("open");
    db.migrate().await.expect("migrate");
    for (id, prefix, name) in [("log", "LOG", "Log"), ("spa", "SPA", "Spa")] {
        sqlx::query(
            "INSERT INTO projects (id, prefix, name, created_at) VALUES (?, ?, ?, '2026-01-01T00:00:00.000Z')",
        )
        .bind(id)
        .bind(prefix)
        .bind(name)
        .execute(db.pool())
        .await
        .expect("project");
    }
    db
}

fn task(value: Value) -> NewTask {
    serde_json::from_value(value).expect("task")
}

fn filters(value: Value) -> TaskFilters {
    serde_json::from_value(value).expect("filters")
}

fn search(value: Value) -> ActivitySearch {
    serde_json::from_value(value).expect("search")
}

fn documents(value: Value) -> DocumentQuery {
    serde_json::from_value(value).expect("documents")
}

async fn seed(db: &Db) -> String {
    ensure_tag(db, "rust").await.expect("tag");
    let created = create_task(
        db,
        std::path::Path::new(""),
        task(json!({"project_id": "log", "title": "One", "tags": ["rust"]})),
    )
    .await
    .expect("log task");
    create_task(
        db,
        std::path::Path::new(""),
        task(json!({"project_id": "spa", "title": "Two"})),
    )
    .await
    .expect("spa task");
    created.task.id.as_str().to_string()
}

async fn insert_activity(db: &Db, entity: &str, entity_id: &str, entity_task_id: Option<&str>) {
    sqlx::query(
        "INSERT INTO activity (created_at, source, client, op, entity, entity_id, entity_task_id, fields, changes)
         VALUES ('2026-01-01T00:00:00.000Z', 'ui', NULL, 'tasks_update', ?, ?, ?, '[]', '[]')",
    )
    .bind(entity)
    .bind(entity_id)
    .bind(entity_task_id)
    .execute(db.pool())
    .await
    .expect("activity");
}

#[tokio::test]
async fn project_filters_ignore_case() {
    let db = database().await;
    seed(&db).await;

    let lower = list_tasks(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        &filters(json!({"project_id": "log"})),
    )
    .await
    .expect("list");
    let upper = list_tasks(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        &filters(json!({"project_id": "LOG"})),
    )
    .await
    .expect("list");
    assert_eq!(lower.total, 1);
    assert_eq!(upper.total, lower.total);

    let lower_excluded = list_tasks(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        &filters(json!({"exclude_project_id": "spa"})),
    )
    .await
    .expect("list");
    let upper_excluded = list_tasks(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        &filters(json!({"exclude_project_id": "SPA"})),
    )
    .await
    .expect("list");
    assert_eq!(lower_excluded.total, 1);
    assert_eq!(upper_excluded.total, lower_excluded.total);

    let project = get_project(&db, &xboct_log_core::Access::local().read_scope(), "LOG")
        .await
        .expect("get")
        .expect("project");
    assert_eq!(project.id.as_str(), "log");
}

#[tokio::test]
async fn project_scoped_reads_ignore_case() {
    let db = database().await;
    let key = seed(&db).await;
    let scope = create_scope(&db, &ProjectId::new("log"), "Area")
        .await
        .expect("scope");
    let document = create_document(&db, "log", DocumentKind::Adr, "Choice", "", None)
        .await
        .expect("document");

    let lower_tags = list_tags(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        &TagQuery {
            project_ids: vec![ProjectId::new("log")],
            statuses: Vec::new(),
        },
    )
    .await
    .expect("tags");
    let upper_tags = list_tags(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        &TagQuery {
            project_ids: vec![ProjectId::new("LOG")],
            statuses: Vec::new(),
        },
    )
    .await
    .expect("tags");
    assert_eq!(lower_tags.len(), 1);
    assert_eq!(upper_tags, lower_tags);

    let lower_scopes = list_scopes(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        Some(&ProjectId::new("log")),
    )
    .await
    .expect("scopes");
    let upper_scopes = list_scopes(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        Some(&ProjectId::new("LOG")),
    )
    .await
    .expect("scopes");
    assert_eq!(lower_scopes.len(), 1);
    assert_eq!(upper_scopes, lower_scopes);

    let task_id: String = sqlx::query_scalar(
        "SELECT id FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(&key)
    .fetch_one(db.pool())
    .await
    .expect("task id");
    insert_activity(&db, "project", "log", None).await;
    insert_activity(&db, "task", &key, None).await;
    insert_activity(&db, "task", "other", Some(&task_id)).await;
    insert_activity(&db, "scope", &scope.id.get().to_string(), None).await;
    insert_activity(&db, "document", document.id.as_str(), None).await;
    let lower_activity = search_activity(&db, &search(json!({"project_id": "log"})))
        .await
        .expect("activity");
    let upper_activity = search_activity(&db, &search(json!({"project_id": "LOG"})))
        .await
        .expect("activity");
    assert_eq!(lower_activity.total, 5);
    assert_eq!(upper_activity.total, lower_activity.total);

    let lower_documents = query_documents(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        None,
        &documents(json!({"project_id": "log"})),
    )
    .await
    .expect("documents");
    let upper_documents = query_documents(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        None,
        &documents(json!({"project_id": "LOG"})),
    )
    .await
    .expect("documents");
    assert_eq!(lower_documents.total, 1);
    assert_eq!(upper_documents.total, lower_documents.total);
}

#[tokio::test]
async fn project_details_reports_scope_counts() {
    let db = database().await;
    let area = create_scope(&db, &ProjectId::new("LOG"), "Area")
        .await
        .expect("area");
    let empty = create_scope(&db, &ProjectId::new("log"), "Empty")
        .await
        .expect("empty");
    create_task(
        &db,
        std::path::Path::new(""),
        task(json!({"project_id": "log", "title": "One", "scope_id": area.id.get()})),
    )
    .await
    .expect("task");
    create_task(
        &db,
        std::path::Path::new(""), task(json!({"project_id": "log", "title": "Epic", "is_epic": true, "scope_id": area.id.get()})),
    )
    .await
    .expect("epic");

    let project = get_project(&db, &xboct_log_core::Access::local().read_scope(), "LOG")
        .await
        .expect("get")
        .expect("project");
    let details = project_details(&db, &xboct_log_core::Access::local().read_scope(), project)
        .await
        .expect("details");
    assert_eq!(details.scope_counts.len(), 2);
    assert_eq!(details.scope_counts[0].scope_id, area.id);
    assert_eq!(details.scope_counts[0].name, "Area");
    assert_eq!(details.scope_counts[0].tasks, 1);
    assert_eq!(details.scope_counts[0].epics, 1);
    assert_eq!(details.scope_counts[1].scope_id, empty.id);
    assert_eq!(details.scope_counts[1].name, "Empty");
    assert_eq!(details.scope_counts[1].tasks, 0);
    assert_eq!(details.scope_counts[1].epics, 0);
}

#[tokio::test]
async fn a_concurrent_tag_creation_returns_the_existing_record() {
    let db = database().await;
    let created = ensure_tag(&db, "rust").await.expect("first create");
    let raced = ensure_tag(&db, "rust").await.expect("concurrent create");
    assert_eq!(created.name, raced.name);
    assert!(!raced.archived);
}

#[tokio::test]
async fn a_duplicate_project_prefix_reports_a_conflict() {
    let db = database().await;
    sqlx::query("INSERT INTO projects (id, slug, prefix, name, created_at) VALUES ('RACED001', 'raced', 'RAC', 'Raced', '2026-01-01T00:00:00.000Z')")
        .execute(db.pool())
        .await
        .expect("the existing insert");

    let error = create_project(
        &db,
        xboct_log_core::NewProject {
            name: "Second racer".into(),
            prefix: "RAC".into(),
            repo: None,
        },
    )
    .await
    .expect_err("the prefix is taken");
    assert_eq!(error.kind(), AppErrorKind::Conflict);
    assert_eq!(
        error.message(),
        "project id, slug, prefix or repository already exists"
    );
}

#[tokio::test]
async fn project_writes_store_canonical_id() {
    let db = database().await;

    let scope = create_scope(&db, &ProjectId::new("LOG"), "Area")
        .await
        .expect("scope");
    assert_eq!(scope.project_id.as_str(), "log");
    assert!(
        create_scope(&db, &ProjectId::new("LOG"), "Area")
            .await
            .is_err()
    );

    let document = create_document(&db, "LOG", DocumentKind::Adr, "Choice", "", None)
        .await
        .expect("document");
    assert_eq!(document.project_id, "log");
}
