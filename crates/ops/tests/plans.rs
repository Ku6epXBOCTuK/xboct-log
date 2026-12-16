use std::sync::Arc;

use serde_json::json;
use xboct_log_core::{
    AppErrorKind, Config, Db, Events, RequestMeta, TaskKey, TaskUuid, delete_task, move_task,
};
use xboct_log_ops::{Ctx, dispatch};

async fn context() -> Ctx {
    let db = Db::open(":memory:").await.unwrap();
    db.migrate().await.unwrap();
    for (id, prefix) in [("log", "LOG"), ("spa", "SPA")] {
        sqlx::query(
            "INSERT INTO projects (id, prefix, name, created_at) VALUES (?, ?, ?, '2026-01-01T00:00:00.000Z')",
        )
        .bind(id)
        .bind(prefix)
        .bind(id)
        .execute(db.pool())
        .await
        .unwrap();
    }
    for (_key, project, number) in [("LOG-1", "log", 1), ("SPA-1", "spa", 1)] {
        let uuid = TaskUuid::generate();
        sqlx::query(
            "INSERT INTO tasks (id, project_id, number, is_epic, title, status, priority, created_at, updated_at)
             VALUES (?, ?, ?, 0, 'task', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .bind(uuid.as_str())
        .bind(project)
        .bind(number)
        .execute(db.pool())
        .await
        .unwrap();
    }
    let config =
        Config::from_lookup(|name| (name == "XBOCT_LOG_DB").then(|| ":memory:".to_string()))
            .expect("config");
    Ctx::new(
        Arc::new(db),
        Arc::new(Events::new()),
        Arc::new(config),
        xboct_log_core::Access::local(),
        RequestMeta::fixture(),
    )
}

async fn call(ctx: &Ctx, op: &str, input: serde_json::Value) -> serde_json::Value {
    dispatch(ctx, op, input)
        .await
        .unwrap_or_else(|error| panic!("{op}: {error}"))
}

#[tokio::test]
async fn plans_list_filters_by_status() {
    let ctx = context().await;
    for (name, status) in [
        ("A backlog", "backlog"),
        ("B active", "active"),
        ("C done", "done"),
        ("D cancelled", "cancelled"),
    ] {
        call(
            &ctx,
            "plans_create",
            json!({"name": name, "status": status}),
        )
        .await;
    }

    fn names(value: &serde_json::Value) -> Vec<&str> {
        value["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["name"].as_str().unwrap())
            .collect()
    }

    assert_eq!(
        names(&call(&ctx, "plans_list", json!({})).await),
        ["A backlog", "B active", "C done", "D cancelled"]
    );
    assert_eq!(
        names(&call(&ctx, "plans_list", json!({"status": "active"})).await),
        ["B active"]
    );
    assert_eq!(
        names(&call(&ctx, "plans_list", json!({"status": ["backlog", "active"]}),).await),
        ["A backlog", "B active"]
    );
    assert_eq!(
        names(&call(&ctx, "plans_list", json!({"status": ["done", "cancelled"]}),).await),
        ["C done", "D cancelled"]
    );
}

#[tokio::test]
async fn plans_list_filters_by_query() {
    let ctx = context().await;
    for (name, status) in [
        ("Alpha One", "backlog"),
        ("Beta Two", "active"),
        ("Gamma Three", "done"),
    ] {
        call(
            &ctx,
            "plans_create",
            json!({"name": name, "status": status}),
        )
        .await;
    }

    fn names(value: &serde_json::Value) -> Vec<&str> {
        value["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["name"].as_str().unwrap())
            .collect()
    }

    assert_eq!(
        names(&call(&ctx, "plans_list", json!({"q": "alpha"})).await),
        ["Alpha One"]
    );
    assert_eq!(
        names(&call(&ctx, "plans_list", json!({"q": "BETA"})).await),
        ["Beta Two"]
    );
    assert_eq!(
        names(&call(&ctx, "plans_list", json!({"q": "two"})).await),
        ["Beta Two"]
    );
    assert_eq!(
        names(&call(&ctx, "plans_list", json!({"q": "  "})).await),
        ["Alpha One", "Beta Two", "Gamma Three"]
    );
    assert_eq!(
        names(&call(&ctx, "plans_list", json!({"q": "PL-1"})).await),
        ["Alpha One"]
    );
    assert_eq!(
        names(&call(&ctx, "plans_list", json!({"q": "pl-2"})).await),
        ["Beta Two"]
    );
    assert_eq!(
        names(&call(&ctx, "plans_list", json!({"q": "a", "status": ["active"]})).await),
        ["Beta Two"]
    );
}

#[tokio::test]
async fn plan_ops_keep_mixed_items_and_notes_across_moves() {
    let ctx = context().await;
    let plan = call(
        &ctx,
        "plans_create",
        json!({"name": "Roadmap", "status": "active"}),
    )
    .await;
    let plan_id = plan["id"].as_str().unwrap();

    call(
        &ctx,
        "plans_items_add",
        json!({"plan_id": plan_id, "task_ids": ["LOG-1"]}),
    )
    .await;
    call(
        &ctx,
        "plans_items_add",
        json!({"plan_id": plan_id, "task_ids": ["SPA-1"]}),
    )
    .await;
    call(
        &ctx,
        "tasks_close",
        json!({"task_id": "LOG-1", "reason": "fixed"}),
    )
    .await;
    let listed = call(&ctx, "plans_list", json!({})).await;
    assert_eq!(listed["items"][0]["tasks_count"], 2);
    assert_eq!(listed["items"][0]["closed_tasks_count"], 1);

    let reordered = call(
        &ctx,
        "plans_reorder",
        json!({"plan_id": plan_id, "task_ids": ["SPA-1", "LOG-1"]}),
    )
    .await;
    assert_eq!(reordered["items"][0]["key"], "SPA-1");
    assert_eq!(reordered["items"][1]["key"], "LOG-1");

    let note = call(
        &ctx,
        "plans_notes_add",
        json!({"plan_id": plan_id, "task_id": "LOG-1", "body": "first"}),
    )
    .await;
    let note_id = note["id"].as_str().unwrap();
    call(
        &ctx,
        "plans_notes_edit",
        json!({"note_id": note_id, "body": "second"}),
    )
    .await;
    let notes = call(&ctx, "plans_notes_list", json!({"plan_id": plan_id})).await;
    assert_eq!(notes["items"][0]["body"], "second");

    let moved = move_task(&ctx.db, &TaskKey::from("LOG-1"), "spa")
        .await
        .expect("move");
    assert_eq!(moved.id.as_str(), "SPA-2");
    let items = call(
        &ctx,
        "plans_reorder",
        json!({"plan_id": plan_id, "task_ids": ["SPA-1", "SPA-2"]}),
    )
    .await;
    assert_eq!(items["items"][1]["key"], "SPA-2");
    let notes = call(&ctx, "plans_notes_list", json!({"plan_id": plan_id})).await;
    assert_eq!(notes["items"][0]["key"], "SPA-2");

    delete_task(&ctx.db, &TaskKey::from("SPA-2"))
        .await
        .expect("delete task");
    let stored = call(&ctx, "plans_get", json!({"plan_id": plan_id})).await;
    assert_eq!(stored["tasks_count"], 1);

    call(&ctx, "plans_delete", json!({"plan_id": plan_id})).await;
    assert_eq!(
        call(&ctx, "plans_list", json!({})).await["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        call(&ctx, "plans_list", json!({"deleted_only": true})).await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    call(&ctx, "plans_restore", json!({"plan_id": plan_id})).await;
    assert_eq!(
        call(&ctx, "plans_list", json!({})).await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let notes = call(&ctx, "plans_notes_list", json!({"plan_id": plan_id})).await;
    assert_eq!(notes["items"][0]["key"], "SPA-2");
}

#[tokio::test]
async fn plan_item_list_hides_epics_until_asked_and_reorders_every_member() {
    let ctx = context().await;
    let epic_id = TaskUuid::generate();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, number, is_epic, title, status, priority, created_at, updated_at)
         VALUES (?, 'log', 2, 1, 'epic', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
    )
    .bind(epic_id.as_str())
    .execute(ctx.db.pool())
    .await
    .unwrap();
    let child_id = TaskUuid::generate();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, number, is_epic, epic_id, title, status, priority, created_at, updated_at)
         VALUES (?, 'log', 5, 0, ?, 'child', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
    )
    .bind(child_id.as_str())
    .bind(epic_id.as_str())
    .execute(ctx.db.pool())
    .await
    .unwrap();
    let plan = call(&ctx, "plans_create", json!({"name": "Roadmap"})).await;
    let plan_id = plan["id"].as_str().unwrap();
    call(
        &ctx,
        "plans_items_add",
        json!({"plan_id": plan_id, "task_ids": ["LOG-2"]}),
    )
    .await;

    let hidden = call(&ctx, "plans_items_list", json!({"plan_id": plan_id})).await;
    assert_eq!(hidden["items"][0]["id"], "LOG-5");
    assert_eq!(hidden["total"], 1);
    let full = call(
        &ctx,
        "plans_items_list",
        json!({"plan_id": plan_id, "include_epics": true, "unfinished": false}),
    )
    .await;
    let keys = full["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(keys, ["LOG-5", "LOG-2"]);

    let error = dispatch(
        &ctx,
        "plans_reorder",
        json!({"plan_id": plan_id, "task_ids": ["LOG-2", "LOG-5"]}),
    )
    .await
    .expect_err("epic before child");
    assert_eq!(error.kind(), AppErrorKind::Validation);
    let reordered = call(
        &ctx,
        "plans_reorder",
        json!({"plan_id": plan_id, "task_ids": ["LOG-5", "LOG-2"]}),
    )
    .await;
    assert_eq!(reordered["items"][1]["key"], "LOG-2");
}

#[tokio::test]
async fn plan_note_history_and_restore_ops() {
    let ctx = context().await;
    let plan = call(
        &ctx,
        "plans_create",
        json!({"name": "Roadmap", "status": "active"}),
    )
    .await;
    let plan_id = plan["id"].as_str().unwrap();
    call(
        &ctx,
        "plans_items_add",
        json!({"plan_id": plan_id, "task_ids": ["LOG-1"]}),
    )
    .await;
    let note = call(
        &ctx,
        "plans_notes_add",
        json!({"plan_id": plan_id, "task_id": "LOG-1", "body": "first"}),
    )
    .await;
    let note_id = note["id"].as_str().unwrap();
    let created_at = note["created_at"].as_str().unwrap();

    let stale = dispatch(
        &ctx,
        "plans_notes_edit",
        json!({"note_id": note_id, "body": "stale", "expected_edited_at": "wrong"}),
    )
    .await
    .expect_err("stale edit");
    assert_eq!(stale.kind(), xboct_log_core::AppErrorKind::Conflict);
    assert_eq!(
        call(&ctx, "plans_notes_list", json!({"plan_id": plan_id})).await["items"][0]["body"],
        "first"
    );

    let edited = call(
        &ctx,
        "plans_notes_edit",
        json!({"note_id": note_id, "body": "second", "expected_edited_at": created_at}),
    )
    .await;
    let edited_at = edited["edited_at"].as_str().unwrap();
    let revisions = call(
        &ctx,
        "plans_notes_revisions_list",
        json!({"note_id": note_id}),
    )
    .await;
    assert_eq!(revisions["items"][0]["body"], "first");
    assert_eq!(revisions["items"][0]["entity_id"], note_id);

    let stale = dispatch(
        &ctx,
        "plans_notes_edit",
        json!({"note_id": note_id, "body": "stale", "expected_edited_at": created_at}),
    )
    .await
    .expect_err("stale after edit");
    assert_eq!(stale.kind(), xboct_log_core::AppErrorKind::Conflict);
    call(
        &ctx,
        "plans_notes_edit",
        json!({"note_id": note_id, "body": "third", "expected_edited_at": edited_at}),
    )
    .await;

    call(&ctx, "plans_notes_delete", json!({"note_id": note_id})).await;
    assert!(
        call(&ctx, "plans_notes_list", json!({"plan_id": plan_id})).await["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        call(
            &ctx,
            "plans_notes_deleted_list",
            json!({"plan_id": plan_id})
        )
        .await["items"][0]["id"],
        note_id
    );
    assert_eq!(
        call(
            &ctx,
            "plans_notes_revisions_list",
            json!({"note_id": note_id})
        )
        .await["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    call(&ctx, "plans_notes_restore", json!({"note_id": note_id})).await;
    assert_eq!(
        call(&ctx, "plans_notes_list", json!({"plan_id": plan_id})).await["items"][0]["body"],
        "third"
    );
    assert!(
        call(
            &ctx,
            "plans_notes_deleted_list",
            json!({"plan_id": plan_id})
        )
        .await["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    call(&ctx, "plans_notes_restore", json!({"note_id": note_id})).await;
}

#[tokio::test]
async fn plan_update_merges_flat_fields_with_a_nested_patch() {
    let ctx = context().await;
    let plan = call(
        &ctx,
        "plans_create",
        json!({"name": "Plan", "description": "old"}),
    )
    .await;
    let id = plan["id"].as_str().unwrap();

    let updated = call(
        &ctx,
        "plans_update",
        json!({"plan_id": id, "name": "Flat name", "patch": {"description": "Nested description"}}),
    )
    .await;
    assert_eq!(updated["name"], "Flat name");
    assert_eq!(updated["description"], "Nested description");

    let conflict = call(
        &ctx,
        "plans_update",
        json!({"plan_id": id, "name": "Flat again", "patch": {"name": "Nested name"}}),
    )
    .await;
    assert_eq!(conflict["name"], "Nested name");

    let empty_patch = call(
        &ctx,
        "plans_update",
        json!({"plan_id": id, "status": "active", "patch": {}}),
    )
    .await;
    assert_eq!(empty_patch["status"], "active");
}

#[tokio::test]
async fn plan_update_rejects_an_invalid_nested_patch_at_parse_time() {
    let ctx = context().await;
    let error = dispatch(
        &ctx,
        "plans_update",
        json!({"plan_id": "PL-1", "patch": {"status": "bogus"}}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Validation);
    assert!(
        error.message().contains("patch.status"),
        "{}",
        error.message()
    );
}
