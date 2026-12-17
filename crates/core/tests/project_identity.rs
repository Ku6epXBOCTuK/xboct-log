use serde_json::json;
use xboct_log_core::{
    Db, DocumentIdRef, DocumentKey, DocumentKind, DocumentPatch, NewProject, NewTask, PlanStatus,
    ProjectPatch, TaskKey, TaskPatch, add_comment, add_plan_items, add_plan_note, create_document,
    create_plan, create_project, create_task, get_project, resolve_document_id, resolve_task_id,
    resolve_task_id_str, update_document, update_project, update_task,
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
    let stored = get_project(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        created.id.as_str(),
    )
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
async fn saves_long_reference_numbers_as_text() {
    let db = database().await;
    let created = create_project(&db, project("Long refs", "LOG"))
        .await
        .expect("create project");
    let long = "LOG-99999999999999999999";
    let task_uri = format!("xboctlog://task/{}/1", created.id.as_str());
    let document_uri = format!("xboctlog://document/{}/1", created.id.as_str());

    let first = create_task(
        &db,
        std::path::Path::new(""),
        serde_json::from_value::<NewTask>(
            json!({"project_id": created.id.as_str(), "title": "One"}),
        )
        .expect("task"),
    )
    .await
    .expect("create first task");
    let second = create_task(
        &db,
        std::path::Path::new(""),
        serde_json::from_value::<NewTask>(json!({
            "project_id": created.id.as_str(),
            "title": "Two",
            "description": format!("see {long} and LOG-1")
        }))
        .expect("task"),
    )
    .await
    .expect("create second task");
    assert_eq!(
        second.task.description.as_deref(),
        Some(format!("see {long} and [LOG-1]({task_uri})").as_str())
    );

    let updated = update_task(
        &db,
        &second.task.id,
        TaskPatch {
            description: Some(format!("edit {long} LOG-1")),
            ..TaskPatch::default()
        },
    )
    .await
    .expect("update task");
    assert_eq!(
        updated.task.description.as_deref(),
        Some(format!("edit {long} [LOG-1]({task_uri})").as_str())
    );

    let first_doc = create_document(
        &db,
        created.id.as_str(),
        DocumentKind::Adr,
        "First",
        "",
        None,
    )
    .await
    .expect("create first document");
    let second_doc = create_document(
        &db,
        created.id.as_str(),
        DocumentKind::Adr,
        "Second",
        &format!("{long} log-doc-1"),
        None,
    )
    .await
    .expect("create second document");
    assert_eq!(
        second_doc.body,
        format!("{long} [log-doc-1]({document_uri})")
    );
    let updated_doc = update_document(
        &db,
        &first_doc.id,
        &DocumentPatch {
            body: Some(format!("updated {long} LOG-DOC-1")),
            ..DocumentPatch::default()
        },
        None,
    )
    .await
    .expect("update document");
    assert_eq!(
        updated_doc.body,
        format!("updated {long} [LOG-DOC-1]({document_uri})")
    );

    let comment = add_comment(&db, &first.task.id, &format!("comment {long} LOG-1"))
        .await
        .expect("comment");
    assert_eq!(comment.body, format!("comment {long} [LOG-1]({task_uri})"));

    let plan = create_plan(
        &db,
        "Plan",
        &format!("plan {long} LOG-1"),
        PlanStatus::Active,
    )
    .await
    .expect("plan");
    assert_eq!(plan.description, format!("plan {long} [LOG-1]({task_uri})"));
    add_plan_items(&db, &plan.id, std::slice::from_ref(&first.task.id))
        .await
        .expect("plan item");
    let note = add_plan_note(&db, &plan.id, &first.task.id, &format!("note {long} LOG-1"))
        .await
        .expect("plan note");
    assert_eq!(note.body, format!("note {long} [LOG-1]({task_uri})"));

    assert!(
        resolve_task_id_str(&db, "LOG-9223372036854775807")
            .await
            .is_err()
    );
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
async fn stable_links_survive_archiving_and_prefix_reuse() {
    let db = database().await;
    let created = create_project(&db, project("Twitch Village", "TWIVIL"))
        .await
        .expect("create");
    create_task(
        &db,
        std::path::Path::new(""),
        serde_json::from_value::<NewTask>(json!({
            "project_id": created.id.as_str(),
            "title": "One"
        }))
        .expect("task"),
    )
    .await
    .expect("create first task");
    let old = create_task(
        &db,
        std::path::Path::new(""),
        serde_json::from_value::<NewTask>(json!({
            "project_id": created.id.as_str(),
            "title": "Two",
            "description": "see TWIVIL-1"
        }))
        .expect("task"),
    )
    .await
    .expect("create task");
    let stable_uri = format!("xboctlog://task/{}/1", created.id.as_str());
    assert_eq!(
        old.task.description.as_deref(),
        Some(format!("see [TWIVIL-1]({stable_uri})").as_str())
    );

    update_project(
        &db,
        created.id.as_str(),
        ProjectPatch {
            archived: Some(true),
            ..ProjectPatch::default()
        },
    )
    .await
    .expect("archive");
    let reused = create_project(&db, project("Twitch Village", "TWIVIL"))
        .await
        .expect("reuse");
    create_task(
        &db,
        std::path::Path::new(""),
        serde_json::from_value::<NewTask>(json!({
            "project_id": reused.id.as_str(),
            "title": "One"
        }))
        .expect("task"),
    )
    .await
    .expect("create first task in reused project");
    let new = create_task(
        &db,
        std::path::Path::new(""),
        serde_json::from_value::<NewTask>(json!({
            "project_id": reused.id.as_str(),
            "title": "Two",
            "description": "see TWIVIL-1"
        }))
        .expect("task"),
    )
    .await
    .expect("create task");

    assert_eq!(
        old.task.description.as_deref(),
        Some(format!("see [TWIVIL-1]({stable_uri})").as_str())
    );
    assert_eq!(
        new.task.description.as_deref(),
        Some(format!("see [TWIVIL-1](xboctlog://task/{}/1)", reused.id.as_str()).as_str())
    );
    let resolved = resolve_task_id(&db, &TaskKey::parse(&stable_uri).expect("stable id"))
        .await
        .expect("resolved task");
    assert_eq!(resolved.as_str(), "TWIVIL-ARCH1-1");
}

#[tokio::test]
async fn document_references_resolve_to_the_original_project() {
    let db = database().await;
    let created = create_project(&db, project("Twitch Village", "TWIVIL"))
        .await
        .expect("create");
    let first = create_document(
        &db,
        created.id.as_str(),
        DocumentKind::Adr,
        "First",
        "body",
        None,
    )
    .await
    .expect("create document");
    let second = create_document(
        &db,
        created.id.as_str(),
        DocumentKind::Adr,
        "Second",
        "see TWIVIL-DOC-1",
        None,
    )
    .await
    .expect("create document");
    let stable_uri = format!("xboctlog://document/{}/1", created.id.as_str());
    assert_eq!(second.body, format!("see [TWIVIL-DOC-1]({stable_uri})"));
    let key = DocumentKey::parse(&stable_uri).expect("stable document id");
    assert_eq!(
        resolve_document_id(
            &db,
            &xboct_log_core::Access::local().read_scope(),
            &DocumentIdRef::from(key)
        )
        .await
        .expect("resolved document"),
        first.id
    );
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
