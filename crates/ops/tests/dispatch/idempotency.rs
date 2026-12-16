use std::sync::Arc;

use serde_json::{Value, json};
use xboct_log_core::{Config, Db, Events, RequestMeta};
use xboct_log_ops::{Ctx, dispatch};

async fn context(window: Option<&str>) -> Ctx {
    let db = Db::open(":memory:").await.unwrap();
    db.migrate().await.unwrap();
    let config = Config::from_lookup(|name| match name {
        "XBOCT_LOG_DB" => Some(":memory:".to_string()),
        "XBOCT_LOG_IDEMPOTENCY_WINDOW_SECS" => window.map(str::to_string),
        _ => None,
    })
    .expect("config");
    Ctx::new(
        Arc::new(db),
        Arc::new(Events::new()),
        Arc::new(config),
        xboct_log_core::Access::local(),
        RequestMeta::fixture(),
    )
}

async fn seed(ctx: &Ctx) -> String {
    let project = dispatch(
        ctx,
        "projects_create",
        json!({"name": "Log", "prefix": "LOG"}),
    )
    .await
    .unwrap();
    project["id"].as_str().unwrap().to_string()
}

async fn call(ctx: &Ctx, op: &str, input: Value) -> Value {
    dispatch(ctx, op, input).await.unwrap()
}

async fn task_count(ctx: &Ctx) -> i64 {
    let output = call(ctx, "tasks_list", json!({"limit": 100})).await;
    output["total"].as_i64().unwrap()
}

async fn activity_count(ctx: &Ctx, op: &str) -> i64 {
    let output = call(
        ctx,
        "activity_list",
        json!({"source": "mcp", "op": op, "limit": 200}),
    )
    .await;
    output["total"].as_i64().unwrap()
}

fn batch(project_id: &str) -> Value {
    json!({
        "items": [
            {"project_id": project_id, "title": "First"},
            {"project_id": project_id, "title": "Second", "description": "body"}
        ]
    })
}

#[tokio::test]
async fn repeat_returns_the_stored_batch_without_effects() {
    let ctx = context(None).await;
    let project = seed(&ctx).await;

    let first = call(&ctx, "tasks_create_many", batch(&project)).await;
    let activity = activity_count(&ctx, "tasks_create_many").await;
    let second = call(&ctx, "tasks_create_many", batch(&project)).await;

    assert_eq!(second, first);
    assert_eq!(task_count(&ctx).await, 2);
    assert_eq!(activity_count(&ctx, "tasks_create_many").await, activity);
}

#[tokio::test]
async fn a_replay_of_a_create_with_extras_keeps_one_task() {
    let media = xboct_log_test_support::scratch_dir("idempotency-extras");
    let db = Db::open(":memory:").await.unwrap();
    db.migrate().await.unwrap();
    let config = Config::from_lookup(|name| match name {
        "XBOCT_LOG_DB" => Some(":memory:".to_string()),
        "XBOCT_LOG_MEDIA_DIR" => Some(media.to_string_lossy().into_owned()),
        _ => None,
    })
    .expect("config");
    let ctx = Ctx::new(
        Arc::new(db),
        Arc::new(Events::new()),
        Arc::new(config),
        xboct_log_core::Access::local(),
        RequestMeta::fixture(),
    );
    let project = seed(&ctx).await;
    call(
        &ctx,
        "tasks_create",
        json!({"project_id": project, "title": "Target"}),
    )
    .await;
    let input = json!({
        "project_id": project,
        "title": "With extras",
        "attachments": [{"filename": "note.txt", "content_base64": "aGVsbG8="}],
        "links": [{"field": "relates_to", "target": "LOG-1"}]
    });

    let first = call(&ctx, "tasks_create", input.clone()).await;
    let activity = activity_count(&ctx, "tasks_create").await;
    let second = call(&ctx, "tasks_create", input).await;

    assert_eq!(second, first);
    assert_eq!(task_count(&ctx).await, 2);
    assert_eq!(activity_count(&ctx, "tasks_create").await, activity);
    assert_eq!(std::fs::read_dir(&media).expect("media folder").count(), 1);
}

#[tokio::test]
async fn force_creates_a_new_batch() {
    let ctx = context(None).await;
    let project = seed(&ctx).await;

    let first = call(&ctx, "tasks_create_many", batch(&project)).await;
    let mut forced = batch(&project);
    forced["force"] = json!(true);
    let second = call(&ctx, "tasks_create_many", forced).await;

    assert_ne!(second["items"][0]["id"], first["items"][0]["id"]);
    assert_eq!(task_count(&ctx).await, 4);
}

#[tokio::test]
async fn normalized_input_replays() {
    let ctx = context(None).await;
    let project = seed(&ctx).await;

    let first = call(
        &ctx,
        "tasks_create_many",
        json!({"items": [{"project_id": project, "title": "Same"}]}),
    )
    .await;
    let second = call(
        &ctx,
        "tasks_create_many",
        json!({"items": [{"project_id": project, "title": "Same", "description": ""}]}),
    )
    .await;

    assert_eq!(second, first);
    assert_eq!(task_count(&ctx).await, 1);
}

#[tokio::test]
async fn expired_receipt_does_not_replay() {
    let ctx = context(Some("1")).await;
    let project = seed(&ctx).await;

    call(&ctx, "tasks_create_many", batch(&project)).await;
    tokio::time::sleep(std::time::Duration::from_millis(1_100)).await;
    let second = call(&ctx, "tasks_create_many", batch(&project)).await;

    assert_eq!(second["items"][0]["ok"], json!(true));
    assert_eq!(task_count(&ctx).await, 4);
}

#[tokio::test]
async fn repeat_of_plan_create_has_no_effects() {
    let ctx = context(None).await;
    let input = json!({"name": "Roadmap"});

    let first = call(&ctx, "plans_create", input.clone()).await;
    let activity = activity_count(&ctx, "plans_create").await;
    let second = call(&ctx, "plans_create", input).await;

    assert_eq!(second, first);
    let plans = call(&ctx, "plans_list", json!({})).await;
    assert_eq!(plans["items"].as_array().unwrap().len(), 1);
    assert_eq!(activity_count(&ctx, "plans_create").await, activity);
}

#[tokio::test]
async fn repeated_task_create_returns_one_task() {
    let ctx = context(None).await;
    let project = seed(&ctx).await;
    let input = json!({"project_id": project, "title": "Once"});

    let first = call(&ctx, "tasks_create", input.clone()).await;
    let second = call(&ctx, "tasks_create", input).await;

    assert_eq!(second, first);
    assert_eq!(task_count(&ctx).await, 1);
}
