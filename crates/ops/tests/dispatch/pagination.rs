use super::*;

async fn project(ctx: &Ctx) -> String {
    let created = dispatch(
        ctx,
        "projects_create",
        json!({"name": "Log", "prefix": "LOG"}),
    )
    .await
    .unwrap();
    created["id"].as_str().unwrap().to_string()
}

async fn seed(ctx: &Ctx) {
    let project_id = project(ctx).await;
    for number in 1..=60 {
        dispatch(
            ctx,
            "tasks_create",
            json!({
                "project_id": project_id,
                "title": format!("Task {number}"),
                "description": "x".repeat(4_000),
            }),
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn a_documented_page_has_fifty_items_even_with_long_descriptions() {
    let mut ctx = context().await;
    seed(&ctx).await;
    ctx.meta.source = ActivitySource::Ui;

    let page = dispatch(
        &ctx,
        "tasks_list",
        json!({"offset": 0, "limit": 50, "fields": ["title"]}),
    )
    .await
    .unwrap();

    assert_eq!(page["total"], 60);
    assert_eq!(page["offset"], 0);
    assert_eq!(page["page_size"], 50);
    assert_eq!(page["size"], 50);
    assert_eq!(page["items"].as_array().unwrap().len(), 50);
    assert_eq!(page["next_offset"], 50);
}

#[tokio::test]
async fn a_documented_page_is_bounded_and_has_no_description() {
    let mut ctx = context().await;
    seed(&ctx).await;
    ctx.meta.source = ActivitySource::Ui;

    let page = dispatch(
        &ctx,
        "tasks_list",
        json!({"offset": 50, "limit": 50, "fields": ["title"]}),
    )
    .await
    .unwrap();

    assert_eq!(page["total"], 60);
    assert_eq!(page["offset"], 50);
    assert_eq!(page["page_size"], 50);
    assert_eq!(page["size"], 10);
    assert_eq!(page["items"].as_array().unwrap().len(), 10);
    assert!(page["items"][0].get("description").is_none());
    assert!(page["items"][0].get("short_description").is_none());
    assert!(serde_json::to_string(&page).unwrap().len() < 24 * 1024);
}

#[tokio::test]
async fn a_documented_page_keeps_the_blocked_reason_used_by_the_badge() {
    let mut ctx = context().await;
    let project_id = project(&ctx).await;
    let blocked = dispatch(
        &ctx,
        "tasks_create",
        json!({
            "project_id": project_id,
            "title": "Blocked with a reason",
            "status": "blocked",
            "blocked_reason": "waiting for review",
        }),
    )
    .await
    .unwrap();
    ctx.meta.source = ActivitySource::Ui;

    let page = dispatch(
        &ctx,
        "tasks_list",
        json!({"offset": 0, "limit": 50, "fields": ["title", "blocked_reason"]}),
    )
    .await
    .unwrap();
    let item = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|task| task["id"] == blocked["id"])
        .expect("blocked task is on the first page");

    assert_eq!(item["blocked_reason"], "waiting for review");
}

#[tokio::test]
async fn page_is_rejected_as_an_unknown_field_on_both_surfaces() {
    for source in [ActivitySource::Ui, ActivitySource::Mcp] {
        let mut ctx = context().await;
        ctx.meta.source = source;
        let error = dispatch(&ctx, "tasks_list", json!({"page": 1}))
            .await
            .expect_err("page is not in the published contract");
        let message = error.message();
        assert!(message.contains("page"), "{message}");
        assert!(message.contains("allowed fields"), "{message}");
    }
}

#[tokio::test]
async fn a_deleted_page_keeps_deleted_at_without_hidden_field_rewriting() {
    let mut ctx = context().await;
    let project_id = project(&ctx).await;
    let task = dispatch(
        &ctx,
        "tasks_create",
        json!({"project_id": project_id, "title": "Gone"}),
    )
    .await
    .unwrap();
    dispatch(&ctx, "tasks_delete", json!({"task_id": task["id"]}))
        .await
        .unwrap();
    ctx.meta.source = ActivitySource::Ui;

    let page = dispatch(
        &ctx,
        "tasks_deleted_list",
        json!({"offset": 0, "limit": 50}),
    )
    .await
    .unwrap();

    assert_eq!(page["total"], 1);
    assert!(page["items"][0]["deleted_at"].is_string());
}

#[tokio::test]
async fn mcp_keeps_its_own_pagination_and_budget() {
    let mut ctx = context().await;
    seed(&ctx).await;
    ctx.meta.source = ActivitySource::Mcp;

    let page = dispatch(
        &ctx,
        "tasks_list",
        json!({"limit": 100, "include_description": true}),
    )
    .await
    .unwrap();

    assert_eq!(page["offset"], 0);
    assert_eq!(page["page_size"], 100);
    let size = page["size"].as_u64().unwrap();
    assert!(size > 0 && size < 60);
    assert_eq!(page["next_offset"], size);
    assert_eq!(page["items"].as_array().unwrap().len() as u64, size);
    assert!(page["items"][0].get("description").is_some());
}

#[tokio::test]
async fn mcp_returns_an_oversized_element_whole_and_advances_paging() {
    let mut ctx = context().await;
    let project_id = project(&ctx).await;
    let description = "x".repeat(24 * 1024 * 2);
    for (title, text) in [("A huge", description.as_str()), ("B small", "small")] {
        dispatch(
            &ctx,
            "tasks_create",
            json!({
                "project_id": project_id,
                "title": title,
                "description": text,
            }),
        )
        .await
        .unwrap();
    }
    ctx.meta.source = ActivitySource::Mcp;

    let page = dispatch(
        &ctx,
        "tasks_list",
        json!({"limit": 100, "include_description": true, "sort": "title"}),
    )
    .await
    .unwrap();

    assert_eq!(page["size"], 1);
    assert_eq!(page["next_offset"], 1);
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["items"][0]["title"], "A huge");
    assert_eq!(page["items"][0]["description"], description);
    assert!(serde_json::to_string(&page).unwrap().len() > 24 * 1024);
}

#[tokio::test]
async fn mcp_budget_applies_to_any_list_response() {
    let mut ctx = context().await;
    let project_id = project(&ctx).await;
    for number in 1..=30 {
        dispatch(
            &ctx,
            "documents_create",
            json!({
                "project_id": project_id,
                "kind": "adr",
                "title": format!("Doc {number}"),
                "body": "x".repeat(2_000)
            }),
        )
        .await
        .unwrap();
    }
    ctx.meta.source = ActivitySource::Mcp;

    let page = dispatch(
        &ctx,
        "documents_list",
        json!({"include_body": true, "limit": 100}),
    )
    .await
    .unwrap();

    let size = page["items"].as_array().unwrap().len();
    assert!(size > 0 && size < 30);
    assert!(serde_json::to_string(&page).unwrap().len() <= 24 * 1024);
}
