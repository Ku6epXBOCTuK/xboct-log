use super::*;

#[tokio::test]
async fn dispatches_a_task_list() {
    let ctx = context().await;
    let output = dispatch(&ctx, "tasks_list", json!({ "limit": 5 }))
        .await
        .unwrap();
    assert_eq!(output["total"], 0);
    assert_eq!(output["items"], json!([]));
}

#[tokio::test]
async fn dispatches_a_task_get_error() {
    let ctx = context().await;
    let error = dispatch(&ctx, "tasks_get", json!({ "task_id": "LOG-1" }))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::NotFound);
    assert_eq!(error.message(), "task LOG-1 not found");
}

#[tokio::test]
async fn rejects_unknown_operations_and_fields() {
    let ctx = context().await;
    let unknown = dispatch(&ctx, "tasks_missing", json!({}))
        .await
        .unwrap_err();
    assert_eq!(unknown.kind(), AppErrorKind::NotFound);
    assert_eq!(unknown.message(), "operation tasks_missing not found");

    let field = dispatch(&ctx, "tasks_list", json!({ "titel": "rust" }))
        .await
        .unwrap_err();
    assert_eq!(field.kind(), AppErrorKind::Validation);
    assert!(
        field.message().contains("unknown field"),
        "{}",
        field.message()
    );

    let op = dispatch(&ctx, "activity_list", json!({ "op": "tasks_missing" }))
        .await
        .unwrap_err();
    assert_eq!(op.kind(), AppErrorKind::Validation);
    assert!(
        op.message().contains("unknown operation tasks_missing"),
        "{}",
        op.message()
    );
}

#[tokio::test]
async fn backup_responses_expose_details_without_server_paths() {
    let dir = xboct_log_test_support::scratch_dir("backup-ops");
    let ctx = media_context(&dir).await;
    let root = dir.display().to_string();

    let created = dispatch(&ctx, "backup_create", json!({})).await.unwrap();
    assert!(created.get("path").is_none());
    assert_eq!(created["kind"], "manual");
    let name = created["name"].as_str().unwrap();
    assert!(name.ends_with(".db"));
    assert!(created["size"].as_u64().unwrap() > 0);
    assert!(created["mtime"].is_string());
    assert!(!created.to_string().contains(&root));

    let listed = dispatch(&ctx, "backup_list", json!({})).await.unwrap();
    assert!(!listed.to_string().contains(&root));
    let items = listed["items"].as_array().unwrap();
    assert!(items.iter().all(|item| item.get("path").is_none()));
    assert!(
        items
            .iter()
            .any(|item| item["kind"] == "manual" && item["name"] == name)
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn empty_input_accepts_empty_object_and_rejects_fields() {
    let ctx = context().await;
    dispatch(&ctx, "scopes_project_ids", json!({}))
        .await
        .unwrap();

    let field = dispatch(&ctx, "scopes_project_ids", json!({ "project_id": "log" }))
        .await
        .unwrap_err();
    assert_eq!(field.kind(), AppErrorKind::Validation);
    assert!(
        field.message().contains("unknown field"),
        "{}",
        field.message()
    );
}

#[tokio::test]
async fn request_log_limits_follow_the_operation() {
    let ctx = context().await;

    dispatch(&ctx, "request_log_export", json!({"limit": 10000}))
        .await
        .expect("export accepts its maximum");
    dispatch(&ctx, "request_log_list", json!({"limit": 200}))
        .await
        .expect("list accepts its maximum");

    let export = dispatch(&ctx, "request_log_export", json!({"limit": 10001}))
        .await
        .unwrap_err();
    assert_eq!(export.kind(), AppErrorKind::Validation);
    assert_eq!(export.message(), "limit must be between 1 and 10000");

    let list = dispatch(&ctx, "request_log_list", json!({"limit": 201}))
        .await
        .unwrap_err();
    assert_eq!(list.kind(), AppErrorKind::Validation);
    assert_eq!(list.message(), "limit must be between 1 and 200");
}
