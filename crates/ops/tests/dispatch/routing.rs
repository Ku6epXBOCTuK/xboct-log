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
