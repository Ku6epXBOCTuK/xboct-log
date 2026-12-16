use serde_json::json;
use xboct_log_core::{
    AppErrorKind, AssigneeName, Db, create_assignee, create_task, delete_assignee, list_assignees,
    rename_assignee,
};

async fn database() -> Db {
    let db = Db::open(":memory:").await.expect("open");
    db.migrate().await.expect("migrate");
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(db.pool())
        .await
        .expect("project");
    db
}

fn name(raw: &str) -> AssigneeName {
    AssigneeName::parse(raw).expect("assignee name")
}

fn new_task(assignee: &str) -> xboct_log_core::NewTask {
    serde_json::from_value(json!({
        "project_id": "log",
        "title": "Task",
        "assignee": assignee,
    }))
    .expect("task")
}

#[tokio::test]
async fn unknown_assignee_is_rejected_with_a_create_hint() {
    let db = database().await;
    let error = create_task(&db, std::path::Path::new(""), new_task("Ada"))
        .await
        .expect_err("rejected");
    assert_eq!(error.kind(), AppErrorKind::Validation);
    assert!(
        error.message().contains("assignees_create"),
        "{}",
        error.message()
    );
}

#[tokio::test]
async fn names_keep_case_and_match_in_any_case() {
    let db = database().await;
    create_assignee(&db, &name("Ada")).await.expect("create");
    let duplicate = create_assignee(&db, &name("ADA"))
        .await
        .expect_err("duplicate");
    assert_eq!(duplicate.kind(), AppErrorKind::Validation);

    let created = create_task(&db, std::path::Path::new(""), new_task("ada"))
        .await
        .expect("task");
    assert_eq!(
        created.task.assignee.as_ref().map(|value| value.as_str()),
        Some("Ada")
    );
    let listed = list_assignees(&db, &xboct_log_core::Access::local().read_scope())
        .await
        .expect("list");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, name("Ada"));
    assert_eq!(listed[0].tasks, 1);
}

#[tokio::test]
async fn rename_and_delete_follow_the_assigned_tasks() {
    let db = database().await;
    create_assignee(&db, &name("Ada")).await.expect("create");
    let created = create_task(&db, std::path::Path::new(""), new_task("Ada"))
        .await
        .expect("task");

    rename_assignee(&db, &name("ada"), &name("Grace"))
        .await
        .expect("rename");
    let renamed = xboct_log_core::get_task(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        created.task.id.as_str(),
    )
    .await
    .expect("read");
    assert_eq!(
        renamed.assignee.as_ref().map(|value| value.as_str()),
        Some("Grace")
    );

    delete_assignee(&db, &name("grace")).await.expect("delete");
    let cleared = xboct_log_core::get_task(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        created.task.id.as_str(),
    )
    .await
    .expect("read");
    assert_eq!(cleared.assignee, None);
}
