use std::collections::HashMap;

use super::*;
use xboct_log_core::{AppError, AppErrorKind};

fn details(error: &AppError) -> HashMap<String, String> {
    match error {
        AppError::Context { error, context } => context
            .entries(error.kind())
            .into_iter()
            .map(|(key, value)| (key.as_str().to_string(), value))
            .collect(),
        _ => panic!("a batch error carries its step: {error}"),
    }
}

async fn count(ctx: &Ctx, query: &'static str) -> i64 {
    sqlx::query_scalar::<_, i64>(query)
        .fetch_one(ctx.db.pool())
        .await
        .unwrap()
}

async fn seed_project(ctx: &Ctx) -> String {
    let project = dispatch(
        ctx,
        "projects_create",
        json!({"name": "Log", "prefix": "LOG"}),
    )
    .await
    .unwrap();
    project["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_later_step_error_rolls_back_every_earlier_step() {
    let ctx = context().await;
    let mut events = ctx.events.subscribe();

    let error = dispatch(
        &ctx,
        "xboct_log_batch",
        json!({"calls": [
            {"tool": "projects_create", "args": {"name": "Log", "prefix": "LOG"}},
            {"tool": "tasks_create", "args": {"project_id": {"$ref": "0.id"}, "title": "First"}},
            {"tool": "tasks_comments_add", "args": {"task_id": "LOG-999", "body": "note"}}
        ]}),
    )
    .await
    .unwrap_err();

    let step = details(&error);
    assert_eq!(step.get("index").map(String::as_str), Some("2"));
    assert_eq!(
        step.get("tool").map(String::as_str),
        Some("tasks_comments_add")
    );
    assert_eq!(error.kind(), AppErrorKind::NotFound);
    assert_eq!(count(&ctx, "SELECT count(*) FROM tasks").await, 0);
    assert_eq!(count(&ctx, "SELECT count(*) FROM activity").await, 0);
    assert_eq!(
        count(&ctx, "SELECT count(*) FROM idempotency_receipt").await,
        0
    );
    assert!(events.try_recv().is_err());
}

#[tokio::test]
async fn a_step_reads_what_an_earlier_step_wrote() {
    let ctx = context().await;

    let result = dispatch(
        &ctx,
        "xboct_log_batch",
        json!({"calls": [
            {"tool": "projects_create", "args": {"name": "Log", "prefix": "LOG"}},
            {"tool": "tasks_create", "args": {"project_id": {"$ref": "0.id"}, "title": "First"}},
            {"tool": "tasks_create_many", "args": {"items": [{"project_id": {"$ref": "0.id"}, "title": "Second"}]}},
            {"tool": "tasks_get", "args": {"task_id": {"$ref": "1.id"}}}
        ]}),
    )
    .await
    .unwrap();

    assert_eq!(result["items"][3]["id"], result["items"][1]["id"]);
    assert_eq!(result["items"][2]["items"][0]["ok"], json!(true));
    assert_eq!(count(&ctx, "SELECT count(*) FROM tasks").await, 2);
}

#[tokio::test]
async fn events_are_published_only_after_the_shared_commit() {
    let ctx = context().await;
    let project_id = seed_project(&ctx).await;
    sqlx::query("CREATE TABLE activity_guards (id INTEGER PRIMARY KEY, written INTEGER NOT NULL)")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO activity_guards (id, written) VALUES (1, 0)")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    sqlx::query("CREATE TRIGGER reject_second_activity BEFORE INSERT ON activity BEGIN UPDATE activity_guards SET written = written + 1 WHERE id = 1; SELECT CASE WHEN (SELECT written FROM activity_guards WHERE id = 1) > 1 THEN RAISE(ABORT, 'second activity') END; END")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    let mut events = ctx.events.subscribe();

    assert!(
        dispatch(
            &ctx,
            "xboct_log_batch",
            json!({"calls": [
                {"tool": "tasks_create", "args": {"project_id": &project_id, "title": "First"}},
                {"tool": "tasks_create", "args": {"project_id": &project_id, "title": "Second"}}
            ]}),
        )
        .await
        .is_err()
    );

    assert_eq!(count(&ctx, "SELECT count(*) FROM tasks").await, 0);
    assert!(events.try_recv().is_err());
}

#[tokio::test]
async fn references_are_typed_and_only_point_backwards() {
    let ctx = context().await;
    let project_id = seed_project(&ctx).await;

    let result = dispatch(
        &ctx,
        "xboct_log_batch",
        json!({"calls": [
            {"tool": "tasks_create", "args": {"project_id": &project_id, "title": "First"}},
            {"tool": "tasks_create", "args": {
                "project_id": &project_id,
                "title": "Second",
                "links": [{"field": "relates_to", "target": {"$ref": "0.id"}}]
            }}
        ]}),
    )
    .await
    .unwrap();
    assert_eq!(
        result["items"][1]["links"][0]["target"],
        result["items"][0]["id"]
    );

    let forward = dispatch(
        &ctx,
        "xboct_log_batch",
        json!({"calls": [
            {"tool": "tasks_get", "args": {"task_id": {"$ref": "1.id"}}},
            {"tool": "tasks_get", "args": {"task_id": "LOG-1"}}
        ]}),
    )
    .await
    .unwrap_err();
    assert_eq!(
        details(&forward).get("index").map(String::as_str),
        Some("0")
    );

    let unknown = dispatch(
        &ctx,
        "xboct_log_batch",
        json!({"calls": [
            {"tool": "projects_create", "args": {"name": "Other", "prefix": "OTH"}},
            {"tool": "projects_get", "args": {"project_id": {"$ref": "0.missing"}}}
        ]}),
    )
    .await
    .unwrap_err();
    assert_eq!(
        details(&unknown).get("index").map(String::as_str),
        Some("1")
    );
    assert_eq!(
        count(&ctx, "SELECT count(*) FROM projects WHERE prefix = 'OTH'").await,
        0
    );

    let malformed = dispatch(
        &ctx,
        "xboct_log_batch",
        json!({"calls": [
            {"tool": "tasks_get", "args": {"task_id": {"$ref": "0.id", "extra": true}}}
        ]}),
    )
    .await
    .unwrap_err();
    assert!(malformed.message().contains("invalid $ref"), "{malformed}");
}

#[tokio::test]
async fn excluded_tools_are_rejected_before_any_step_runs() {
    let ctx = context().await;
    for (tool, args) in [
        ("backup_create", json!({})),
        ("xboct_log_call", json!({"tool": "tasks_list", "args": {}})),
        (
            "xboct_log_batch",
            json!({"calls": [{"tool": "tasks_list", "args": {}}]}),
        ),
    ] {
        let error = dispatch(
            &ctx,
            "xboct_log_batch",
            json!({"calls": [{"tool": tool, "args": args}]}),
        )
        .await
        .unwrap_err();
        let step = details(&error);
        assert_eq!(step.get("tool").map(String::as_str), Some(tool));
        assert!(error.message().contains("cannot run in a batch"), "{error}");
    }
    assert_eq!(count(&ctx, "SELECT count(*) FROM tasks").await, 0);
}

#[tokio::test]
async fn step_receipts_are_visible_to_a_repeat_of_the_batch() {
    let ctx = context().await;
    let input = json!({"calls": [
        {"tool": "projects_create", "args": {"name": "Log", "prefix": "LOG"}},
        {"tool": "tasks_create", "args": {"project_id": {"$ref": "0.id"}, "title": "Once"}}
    ]});

    let first = dispatch(&ctx, "xboct_log_batch", input.clone())
        .await
        .unwrap();
    let second = dispatch(&ctx, "xboct_log_batch", input).await.unwrap();

    assert_eq!(second, first);
    assert_eq!(count(&ctx, "SELECT count(*) FROM tasks").await, 1);
    assert_eq!(count(&ctx, "SELECT count(*) FROM activity").await, 2);
}

#[tokio::test]
async fn a_many_step_keeps_its_partial_success() {
    let ctx = context().await;
    let project_id = seed_project(&ctx).await;

    let result = dispatch(
        &ctx,
        "xboct_log_batch",
        json!({"calls": [
            {"tool": "tasks_create_many", "args": {"items": [
                {"project_id": &project_id, "title": "Good"},
                {"project_id": &project_id, "title": "Bad", "epic_id": "LOG-999"}
            ]}}
        ]}),
    )
    .await
    .unwrap();

    assert_eq!(result["items"][0]["items"][0]["ok"], json!(true));
    assert_eq!(result["items"][0]["items"][1]["ok"], json!(false));
    assert_eq!(count(&ctx, "SELECT count(*) FROM tasks").await, 1);
}
