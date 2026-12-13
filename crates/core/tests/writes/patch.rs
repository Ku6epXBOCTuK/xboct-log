use super::*;
use xboct_log_core::TaskKey;
use xboct_log_core::{AppErrorKind, ProjectId, create_scope};

#[tokio::test]
async fn an_explicit_null_clears_string_enum_and_date_fields() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({
            "project_id": "log",
            "title": "Task",
            "assignee": "Ada",
            "estimate": "M",
            "due_at": "2026-12-01",
            "code_path": "crates/core/src/tasks/model.rs"
        })),
    )
    .await
    .expect("create");

    let updated = update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({
            "assignee": null,
            "estimate": null,
            "due_at": null,
            "code_path": null
        })),
    )
    .await
    .expect("clear");

    assert_eq!(updated.task.assignee, None);
    assert_eq!(updated.task.estimate, None);
    assert_eq!(updated.task.due_at, None);
    assert_eq!(updated.task.code_path, None);
    let fields = updated
        .changes
        .iter()
        .map(|change| change.field.as_str())
        .collect::<Vec<_>>();
    assert!(fields.contains(&"assignee"), "{fields:?}");
    assert!(fields.contains(&"estimate"), "{fields:?}");
    assert!(fields.contains(&"due_at"), "{fields:?}");
    assert!(fields.contains(&"code_path"), "{fields:?}");
}

#[tokio::test]
async fn a_missing_field_keeps_its_value() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({
            "project_id": "log",
            "title": "Task",
            "assignee": "Ada",
            "estimate": "M"
        })),
    )
    .await
    .expect("create");

    let updated = update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"title": "Renamed"})),
    )
    .await
    .expect("rename");

    assert_eq!(updated.task.title, "Renamed");
    assert_eq!(
        updated.task.assignee.as_ref().map(|name| name.as_str()),
        Some("Ada")
    );
    assert!(updated.task.estimate.is_some());
}

#[tokio::test]
async fn an_explicit_null_clears_scope_and_epic() {
    let db = open().await;
    let scope = create_scope(&db, &ProjectId::new("log"), "ui")
        .await
        .expect("scope");
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Epic", "is_epic": true})),
    )
    .await
    .expect("epic");
    let child = create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({
            "project_id": "log",
            "title": "Child",
            "epic_id": "LOG-1",
            "scope_id": scope.id.get()
        })),
    )
    .await
    .expect("child");
    assert!(child.task.epic_id.is_some());
    assert_eq!(child.task.scope_id, Some(scope.id));

    let updated = update_task(
        &db,
        &TaskKey::from("LOG-2"),
        patch(json!({"scope": null, "epic_id": null})),
    )
    .await
    .expect("clear");

    assert_eq!(updated.task.epic_id, None);
    assert_eq!(updated.task.scope_id, None);
}

#[tokio::test]
async fn an_explicit_null_clears_closed_and_blocked_reasons() {
    let db = open().await;
    for title in ["Closed", "Blocked"] {
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({"project_id": "log", "title": title})),
        )
        .await
        .expect("create");
    }

    let closed = update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"closed_reason": "fixed"})),
    )
    .await
    .expect("close");
    assert_eq!(closed.task.closed_reason.as_deref(), Some("fixed"));
    let reopened = update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"closed_reason": null})),
    )
    .await
    .expect("clear reason");
    assert_eq!(reopened.task.closed_reason, None);
    assert_eq!(reopened.task.status, Status::Done);

    let blocked = update_task(
        &db,
        &TaskKey::from("LOG-2"),
        patch(json!({"status": "blocked", "blocked_reason": "waiting"})),
    )
    .await
    .expect("block");
    assert_eq!(blocked.task.blocked_reason.as_deref(), Some("waiting"));
    let unblocked_reason = update_task(
        &db,
        &TaskKey::from("LOG-2"),
        patch(json!({"blocked_reason": null})),
    )
    .await
    .expect("clear reason");
    assert_eq!(unblocked_reason.task.blocked_reason, None);
    assert_eq!(unblocked_reason.task.status, Status::Backlog);
}

#[tokio::test]
async fn clearing_a_manual_reason_keeps_a_task_blocked_by_a_link() {
    let db = open().await;
    for title in ["Blocker", "Dependent"] {
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({"project_id": "log", "title": title})),
        )
        .await
        .expect("create");
    }
    add_blocker(&db, &TaskKey::from("LOG-2"), &TaskKey::from("LOG-1"))
        .await
        .expect("blocker");
    update_task(
        &db,
        &TaskKey::from("LOG-2"),
        patch(json!({"status": "blocked", "blocked_reason": "vendor answer"})),
    )
    .await
    .expect("manual reason");

    let cleared = update_task(
        &db,
        &TaskKey::from("LOG-2"),
        patch(json!({"blocked_reason": null})),
    )
    .await
    .expect("clear reason");
    assert_eq!(cleared.task.status, Status::Blocked);
    assert_eq!(cleared.task.blocked_reason, None);
    assert_eq!(cleared.task.blocked_by, vec!["LOG-1"]);
}

#[tokio::test]
async fn a_null_scope_conflicts_with_an_explicit_scope_id() {
    let db = open().await;
    let scope = create_scope(&db, &ProjectId::new("log"), "ui")
        .await
        .expect("scope");
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({
            "project_id": "log",
            "title": "Task",
            "scope_id": scope.id.get()
        })),
    )
    .await
    .expect("create");

    let error = update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"scope": null, "scope_id": scope.id.get()})),
    )
    .await
    .expect_err("conflicting scope");
    assert_eq!(error.kind(), AppErrorKind::Validation);
    assert!(
        error.message().contains("scope is null"),
        "{}",
        error.message()
    );
}

#[tokio::test]
async fn an_explicit_null_is_a_change_while_an_empty_patch_is_not() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Task", "assignee": "Ada"})),
    )
    .await
    .expect("create");

    let error = update_task(&db, &TaskKey::from("LOG-1"), patch(json!({})))
        .await
        .expect_err("empty patch");
    assert!(error.message().contains("nothing to update"));

    let updated = update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"assignee": null})),
    )
    .await
    .expect("clear");
    assert_eq!(updated.task.assignee, None);
}

#[tokio::test]
async fn updates_the_tags_of_a_task() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Task", "tags": ["docs"]})),
    )
    .await
    .expect("create");

    let updated = jsonv(
        update_task(
            &db,
            &TaskKey::from("LOG-1"),
            patch(json!({"tags": ["bug", "dx"]})),
        )
        .await
        .expect("update"),
    );
    assert_eq!(updated["tags"], json!(["bug", "dx"]));

    let updated = jsonv(
        update_task(
            &db,
            &TaskKey::from("LOG-1"),
            patch(json!({"tags": ["bug"]})),
        )
        .await
        .expect("single tag"),
    );
    assert_eq!(updated["tags"], json!(["bug"]));
}
