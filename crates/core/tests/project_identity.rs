use serde_json::json;
use xboct_log_core::{
    Db, DocumentKind, NewProject, NewTask, ProjectPatch, create_document, create_project,
    create_task, get_project, update_project,
};

async fn database() -> Db {
    let db = Db::open(":memory:").await.expect("open");
    db.migrate().await.expect("migrate");
    db
}

fn project(name: &str, prefix: &str) -> NewProject {
    NewProject {
        name: name.to_string(),
        prefix: prefix.to_string(),
        repo: None,
    }
}

#[tokio::test]
async fn generated_key_stays_stable_and_slug_follows_the_name() {
    let db = database().await;
    let created = create_project(&db, project("Twitch Village MPV", "TWIVIL"))
        .await
        .expect("create");

    assert_eq!(created.slug, "twitch-village-mpv");
    assert_eq!(created.id.as_str().len(), 8);
    assert_ne!(created.id.as_str(), created.slug);
    let before = create_task(
        &db,
        std::path::Path::new(""),
        serde_json::from_value::<NewTask>(
            json!({"project_id": created.id.as_str(), "title": "One"}),
        )
        .expect("task"),
    )
    .await
    .expect("create task");
    assert_eq!(before.task.id.as_str(), "TWIVIL-1");

    let renamed = update_project(
        &db,
        created.id.as_str(),
        ProjectPatch {
            name: Some("MVP".to_string()),
            ..ProjectPatch::default()
        },
    )
    .await
    .expect("rename");

    assert_eq!(renamed.id, created.id);
    assert_eq!(renamed.id, created.id);
    assert_eq!(renamed.slug, "mvp");
    assert_eq!(renamed.name, "MVP");
    let stored = get_project(&db, created.id.as_str())
        .await
        .expect("get")
        .expect("project");
    assert_eq!(stored.slug, "mvp");
    let after =
        sqlx::query_scalar::<_, String>("SELECT key FROM task_keys WHERE key LIKE 'TWIVIL%'")
            .fetch_one(db.pool())
            .await
            .expect("task key");
    assert_eq!(after, "TWIVIL-1");
}

#[tokio::test]
async fn archiving_rekeys_display_names_but_keeps_internal_identity() {
    let db = database().await;
    let created = create_project(&db, project("Twitch Village", "TWIVIL"))
        .await
        .expect("create");
    let task = create_task(
        &db,
        std::path::Path::new(""),
        serde_json::from_value::<NewTask>(
            json!({"project_id": created.id.as_str(), "title": "One"}),
        )
        .expect("task"),
    )
    .await
    .expect("create task");
    let document = create_document(
        &db,
        created.id.as_str(),
        DocumentKind::Adr,
        "Choice",
        "",
        None,
    )
    .await
    .expect("create document");
    assert_eq!(task.task.id.as_str(), "TWIVIL-1");
    assert_eq!(document.key, "TWIVIL-DOC-1");

    let archived = update_project(
        &db,
        created.id.as_str(),
        ProjectPatch {
            archived: Some(true),
            ..ProjectPatch::default()
        },
    )
    .await
    .expect("archive");

    assert_eq!(archived.prefix.as_str(), "TWIVIL-ARCH1");
    assert_eq!(archived.slug, "twitch-village-arch1");
    let task_key: String = sqlx::query_scalar("SELECT key FROM task_keys WHERE key LIKE 'TWIVIL%'")
        .fetch_one(db.pool())
        .await
        .expect("task key");
    let document_key: String =
        sqlx::query_scalar("SELECT key FROM document_keys WHERE key LIKE 'TWIVIL%'")
            .fetch_one(db.pool())
            .await
            .expect("document key");
    assert_eq!(task_key, "TWIVIL-ARCH1-1");
    assert_eq!(document_key, "TWIVIL-ARCH1-DOC-1");
    let old_task: Option<String> =
        sqlx::query_scalar("SELECT task_id FROM task_keys WHERE key = 'TWIVIL-1'")
            .fetch_optional(db.pool())
            .await
            .expect("old task key");
    assert!(old_task.is_none());
    let internal_id: String = sqlx::query_scalar("SELECT id FROM tasks WHERE number = 1")
        .fetch_one(db.pool())
        .await
        .expect("task id");
    assert_eq!(internal_id.len(), 36);

    let reuse = create_project(&db, project("Twitch Village", "TWIVIL"))
        .await
        .expect("reuse");
    assert_eq!(reuse.slug, "twitch-village");
    assert_ne!(reuse.id, created.id);
    let new_task = create_task(
        &db,
        std::path::Path::new(""),
        serde_json::from_value::<NewTask>(json!({"project_id": reuse.id.as_str(), "title": "Two"}))
            .expect("task"),
    )
    .await
    .expect("new task");
    assert_eq!(new_task.task.id.as_str(), "TWIVIL-1");
}

#[tokio::test]
async fn archive_suffixes_do_not_collide() {
    let db = database().await;
    let first = create_project(&db, project("First", "ONE"))
        .await
        .expect("first");
    let second = create_project(&db, project("Second", "TWO"))
        .await
        .expect("second");

    let first = update_project(
        &db,
        first.id.as_str(),
        ProjectPatch {
            archived: Some(true),
            ..ProjectPatch::default()
        },
    )
    .await
    .expect("archive one");
    let second = update_project(
        &db,
        second.id.as_str(),
        ProjectPatch {
            archived: Some(true),
            ..ProjectPatch::default()
        },
    )
    .await
    .expect("archive two");

    assert_eq!(first.prefix.as_str(), "ONE-ARCH1");
    assert_eq!(second.prefix.as_str(), "TWO-ARCH1");
}
