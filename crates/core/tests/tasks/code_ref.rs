use super::*;
use xboct_log_core::NewTask;

fn new_task(value: Value) -> NewTask {
    serde_json::from_value(value).unwrap()
}

fn patch(value: Value) -> TaskPatch {
    serde_json::from_value(value).unwrap()
}

#[tokio::test]
async fn code_reference_keeps_its_symbol_when_unrelated_fields_change() {
    let db = database().await;
    let created = create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({
            "project_id": "log",
            "title": "Code reference",
            "code_path": "crates/core/src/tasks/model.rs",
            "code_symbol": "TaskField::as_str"
        })),
    )
    .await
    .expect("create");
    assert_eq!(
        created.task.code_path.as_deref(),
        Some("crates/core/src/tasks/model.rs")
    );
    assert_eq!(
        created.task.code_symbol.as_deref(),
        Some("TaskField::as_str")
    );

    update_task_detailed(
        &db,
        &created.task.id,
        patch(json!({"description": "moved"})),
    )
    .await
    .expect("update");
    let stored = get_task(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        created.task.id.as_str(),
    )
    .await
    .expect("get");
    assert_eq!(
        stored.code_path.as_deref(),
        Some("crates/core/src/tasks/model.rs")
    );
    assert_eq!(stored.code_symbol.as_deref(), Some("TaskField::as_str"));
}

#[tokio::test]
async fn symbol_requires_a_path_and_the_path_stays_inside_the_repository() {
    let db = database().await;
    for path in ["../secret.rs", "/etc/passwd", "src\\main.rs"] {
        let error = create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({
                "project_id": "log",
                "title": "Bad reference",
                "code_path": path,
                "code_symbol": "name"
            })),
        )
        .await
        .expect_err("invalid reference");
        assert_eq!(error.kind(), AppErrorKind::Validation);
    }
    let error = create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({
            "project_id": "log",
            "title": "Missing path",
            "code_symbol": "name"
        })),
    )
    .await
    .expect_err("symbol without path");
    assert_eq!(error.kind(), AppErrorKind::Validation);
}

#[tokio::test]
async fn code_reference_is_filterable_selectable_and_reported_as_a_change() {
    let db = database().await;
    let created = create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({
            "project_id": "log",
            "title": "Indexed reference",
            "code_path": "crates/core/src/tasks/code_ref.rs",
            "code_symbol": "TaskField::as_str"
        })),
    )
    .await
    .expect("create");
    let page = list_tasks(
        &db,
        &xboct_log_core::Access::local().read_scope(),
        &filters(json!({
            "code_path": "tasks/code_ref.rs",
            "fields": ["id", "code_path", "code_symbol"]
        })),
    )
    .await
    .expect("list");
    assert_eq!(page.total, 1);
    assert_eq!(
        page.items[0].as_json()["code_path"],
        "crates/core/src/tasks/code_ref.rs"
    );
    assert_eq!(page.items[0].as_json()["code_symbol"], "TaskField::as_str");
    assert!(page.items[0].as_json().get("title").is_none());

    let updated = update_task_detailed(
        &db,
        &created.task.id,
        patch(json!({"code_symbol": "TaskField::ALL"})),
    )
    .await
    .expect("update");
    assert!(
        updated
            .changes
            .iter()
            .any(|change| change.field.as_str() == "code_symbol")
    );
    assert_eq!(
        updated.task.code_path.as_deref(),
        Some("crates/core/src/tasks/code_ref.rs")
    );
}
