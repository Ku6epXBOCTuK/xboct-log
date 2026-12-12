use super::*;

async fn seeded_task(ctx: &Ctx) -> serde_json::Value {
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    for name in ["Ada", "Grace"] {
        dispatch(ctx, "assignees_create", json!({"name": name}))
            .await
            .expect("assignee");
    }
    dispatch(
        ctx,
        "tasks_create",
        json!({"project_id": "log", "title": "Task", "assignee": "Ada"}),
    )
    .await
    .expect("task")
}

#[tokio::test]
async fn rejects_unknown_fields_in_a_nested_patch() {
    let ctx = context().await;
    let error = dispatch(
        &ctx,
        "tasks_update",
        json!({"task_id": "LOG-1", "patch": {"status": "open", "blocked_by": ["LOG-2"]}}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Validation);
    assert!(
        error.message().contains("blocked_by"),
        "{}",
        error.message()
    );
    assert!(
        error.message().contains("tasks_add_blocker"),
        "{}",
        error.message()
    );
}

#[tokio::test]
async fn rejects_relationship_fields_in_update_many_items() {
    let ctx = context().await;
    let error = dispatch(
        &ctx,
        "tasks_update_many",
        json!({"items": [{"task_id": "LOG-1", "blocked_by": ["LOG-2"]}]}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Validation);
    assert!(
        error.message().contains("blocked_by"),
        "{}",
        error.message()
    );
    assert!(error.message().contains("items[0]"), "{}", error.message());
    assert!(
        error.message().contains("tasks_add_blocker"),
        "{}",
        error.message()
    );

    let alongside = dispatch(
        &ctx,
        "tasks_update_many",
        json!({"items": [{"task_id": "LOG-1", "status": "open", "blocked_by": ["LOG-2"]}]}),
    )
    .await
    .unwrap_err();
    assert_eq!(alongside.kind(), AppErrorKind::Validation);
    assert!(
        alongside.message().contains("blocked_by"),
        "{}",
        alongside.message()
    );
}

#[tokio::test]
async fn a_nested_patch_error_carries_its_path() {
    let ctx = context().await;
    let error = dispatch(
        &ctx,
        "tasks_update",
        json!({"task_id": "LOG-1", "patch": {"priority": "urgent"}}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Validation);
    assert!(
        error.message().contains("patch.priority"),
        "{}",
        error.message()
    );

    let error = dispatch(
        &ctx,
        "tasks_update_many",
        json!({"items": [{"task_id": "LOG-1", "patch": {"priority": "urgent"}}]}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Validation);
    assert!(
        error.message().contains("items[0].patch.priority"),
        "{}",
        error.message()
    );
}

#[tokio::test]
async fn updates_a_task_epic() {
    let ctx = context().await;
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    let epic = dispatch(
        &ctx,
        "tasks_create",
        json!({"project_id": "log", "title": "Epic", "is_epic": true}),
    )
    .await
    .unwrap();
    let task = dispatch(
        &ctx,
        "tasks_create",
        json!({"project_id": "log", "title": "Task"}),
    )
    .await
    .unwrap();
    let epic_id = epic["id"].as_str().unwrap();
    let task_id = task["id"].as_str().unwrap();

    dispatch(
        &ctx,
        "tasks_update",
        json!({"task_id": task_id, "epic_id": epic_id}),
    )
    .await
    .unwrap();

    let updated = dispatch(&ctx, "tasks_get", json!({"task_id": task_id}))
        .await
        .unwrap();
    assert_eq!(updated["epic_id"].as_str(), Some(epic_id));
}

#[tokio::test]
async fn merges_flat_fields_with_a_nested_patch() {
    let ctx = context().await;
    let task = seeded_task(&ctx).await;
    let id = task["id"].as_str().unwrap();

    let updated = dispatch(
        &ctx,
        "tasks_update",
        json!({
            "task_id": id,
            "title": "From flat",
            "priority": "high",
            "patch": {"title": "From patch", "description": "Nested"}
        }),
    )
    .await
    .expect("update");

    assert_eq!(updated["title"], "From patch");
    assert_eq!(updated["priority"], "high");
    assert_eq!(updated["description"], "Nested");
}

#[tokio::test]
async fn a_nested_blank_value_clears_a_flat_value() {
    let ctx = context().await;
    let task = seeded_task(&ctx).await;
    let id = task["id"].as_str().unwrap();
    assert_eq!(task["assignee"], "Ada");

    let updated = dispatch(
        &ctx,
        "tasks_update",
        json!({"task_id": id, "assignee": "Grace", "patch": {"assignee": ""}}),
    )
    .await
    .expect("update");

    assert_eq!(updated["assignee"], json!(null));
}

#[tokio::test]
async fn an_explicit_null_in_a_nested_patch_clears_a_flat_value() {
    let ctx = context().await;
    let task = seeded_task(&ctx).await;
    let id = task["id"].as_str().unwrap();

    let updated = dispatch(
        &ctx,
        "tasks_update",
        json!({"task_id": id, "assignee": "Grace", "patch": {"assignee": null}}),
    )
    .await
    .expect("update");

    assert_eq!(updated["assignee"], json!(null));
}

#[tokio::test]
async fn an_empty_nested_patch_keeps_flat_fields() {
    let ctx = context().await;
    let task = seeded_task(&ctx).await;
    let id = task["id"].as_str().unwrap();

    let updated = dispatch(
        &ctx,
        "tasks_update",
        json!({"task_id": id, "status": "in-progress", "patch": {}}),
    )
    .await
    .expect("update");

    assert_eq!(updated["status"], "in-progress");
}

#[tokio::test]
async fn runs_a_batch_and_reports_each_item() {
    let ctx = context().await;
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();

    let created = dispatch(
        &ctx,
        "tasks_create_many",
        json!({"items": [
            {"project_id": "log", "title": "First"},
            {"project_id": "log", "title": "Second"},
            {"project_id": "ghost", "title": "Third"}
        ]}),
    )
    .await
    .expect("create many");
    assert_eq!(created["succeeded"], 2);
    assert_eq!(created["failed"], 1);
    assert_eq!(created["items"][0]["task"]["id"], "LOG-1");
    assert_eq!(created["items"][1]["task"]["id"], "LOG-2");
    assert_eq!(created["items"][2]["ok"], false);
    assert_eq!(created["items"][2]["id"], serde_json::Value::Null);
    assert_eq!(created["items"][2]["error"]["kind"], "not_found");

    let updated = dispatch(
        &ctx,
        "tasks_update_many",
        json!({"items": [{"task_id": "LOG-1", "status": "in-progress"}]}),
    )
    .await
    .expect("update many");
    assert_eq!(updated["items"][0]["task"]["status"], "in-progress");

    let closed = dispatch(
        &ctx,
        "tasks_close_many",
        json!({"items": [
            {"task_id": "LOG-1", "reason": "fixed"},
            {"task_id": "LOG-404", "reason": "fixed"}
        ]}),
    )
    .await
    .expect("close many");
    assert_eq!(closed["items"][0]["task"]["status"], "done");
    assert_eq!(closed["items"][1]["ok"], false);
}

#[tokio::test]
async fn an_explicit_null_clears_a_field_in_a_batch_item() {
    let ctx = context().await;
    let task = seeded_task(&ctx).await;
    let id = task["id"].as_str().unwrap();

    let updated = dispatch(
        &ctx,
        "tasks_update_many",
        json!({"items": [{"task_id": id, "assignee": null}]}),
    )
    .await
    .expect("update many");

    assert_eq!(updated["items"][0]["task"]["assignee"], json!(null));
}

#[tokio::test]
async fn merges_flat_fields_with_a_nested_patch_in_a_batch_item() {
    let ctx = context().await;
    let task = seeded_task(&ctx).await;
    let id = task["id"].as_str().unwrap();

    let updated = dispatch(
        &ctx,
        "tasks_update_many",
        json!({"items": [{
            "task_id": id,
            "status": "in-progress",
            "patch": {"title": "Batched"}
        }]}),
    )
    .await
    .expect("update many");

    assert_eq!(updated["items"][0]["task"]["status"], "in-progress");
    assert_eq!(updated["items"][0]["task"]["title"], "Batched");
}

#[tokio::test]
async fn an_explicit_null_clears_a_project_repo() {
    let ctx = context().await;
    let created = dispatch(
        &ctx,
        "projects_create",
        json!({
            "name": "Repo",
            "prefix": "REP",
            "repo": "host/owner/name"
        }),
    )
    .await
    .expect("create");
    assert!(created["repo"].is_string());
    let project_id = created["id"].as_str().unwrap();

    let updated = dispatch(
        &ctx,
        "projects_update",
        json!({"project_id": project_id, "patch": {"repo": null}}),
    )
    .await
    .expect("update");
    assert_eq!(updated["repo"], json!(null));
}
