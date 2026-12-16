use super::*;
use xboct_log_core::TaskKey;

fn without_times(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("created_at");
            map.remove("updated_at");
            map.remove("closed_at");
            for item in map.values_mut() {
                without_times(item);
            }
        }
        Value::Array(items) => {
            for item in items {
                without_times(item);
            }
        }
        _ => {}
    }
}

async fn seeded() -> Db {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Epic", "is_epic": true})),
    )
    .await
    .expect("epic");
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Child", "epic_id": "LOG-1"})),
    )
    .await
    .expect("child");
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Waiting"})),
    )
    .await
    .expect("waiting");
    update_task(
        &db,
        &TaskKey::from("LOG-3"),
        patch(json!({"status": "blocked"})),
    )
    .await
    .expect("block");
    sqlx::query(
        "INSERT INTO task_links (source_task_id, target_task_id, link_type, created_at) SELECT source.id, target.id, 'blocks', '2026-01-01T00:00:00.000Z' FROM tasks source, tasks target WHERE source.id = (SELECT task_id FROM task_keys WHERE key = 'LOG-2') AND target.id = (SELECT task_id FROM task_keys WHERE key = 'LOG-3')",
    )
    .execute(db.pool())
    .await
    .expect("link");
    db
}

#[tokio::test]
async fn close_and_patch_produce_the_same_state() {
    let db_close = seeded().await;
    let db_patch = seeded().await;

    let mut closed = jsonv(
        close_task(&db_close, &TaskKey::from("LOG-2"), ClosedReason::Fixed)
            .await
            .expect("close"),
    );
    let mut patched = jsonv(
        update_task(
            &db_patch,
            &TaskKey::from("LOG-2"),
            patch(json!({"status": "done", "closed_reason": "fixed"})),
        )
        .await
        .expect("patch close"),
    );
    without_times(&mut closed);
    without_times(&mut patched);
    assert_eq!(closed, patched);

    assert_eq!(closed["status"], "done");
    assert_eq!(closed["closed_reason"], "fixed");
    assert_eq!(closed["released"][0]["task_id"], "LOG-3");
    assert_eq!(closed["closed_epic"]["id"], "LOG-1");

    for db in [&db_close, &db_patch] {
        let child: (String, Option<String>, i64, Option<String>) = sqlx::query_as(
            "SELECT status, closed_reason, auto_closed, blocked_from_status FROM tasks
             WHERE id = (SELECT task_id FROM task_keys WHERE key = 'LOG-2')",
        )
        .fetch_one(db.pool())
        .await
        .expect("child row");
        assert_eq!(child.0, "done");
        assert_eq!(child.1.as_deref(), Some("fixed"));
        assert_eq!(child.2, 0);
        assert_eq!(child.3, None);

        let waiting: (String, Option<String>) = sqlx::query_as(
            "SELECT status, blocked_from_status FROM tasks
                 WHERE id = (SELECT task_id FROM task_keys WHERE key = 'LOG-3')",
        )
        .fetch_one(db.pool())
        .await
        .expect("waiting row");
        assert_eq!(waiting.0, "backlog");
        assert_eq!(waiting.1, None);
    }
}

#[tokio::test]
async fn rejects_a_reason_that_does_not_match_the_status() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Task"})),
    )
    .await
    .expect("create");

    let error = update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"status": "done", "closed_reason": "wontfix"})),
    )
    .await
    .expect_err("mismatched reason");
    assert!(
        error.message().contains("requires status 'cancelled'"),
        "{}",
        error.message()
    );

    let error = update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"status": "open", "closed_reason": "fixed"})),
    )
    .await
    .expect_err("reason on an open task");
    assert!(
        error.message().contains("requires status 'done'"),
        "{}",
        error.message()
    );
    assert_eq!(
        get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-1")
            .await
            .expect("read")
            .status,
        Status::Backlog
    );
}

#[tokio::test]
async fn a_reason_sets_the_status_and_a_status_change_clears_a_stale_reason() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Task"})),
    )
    .await
    .expect("create");

    let closed = jsonv(
        update_task(
            &db,
            &TaskKey::from("LOG-1"),
            patch(json!({"closed_reason": "duplicate"})),
        )
        .await
        .expect("close by reason"),
    );
    assert_eq!(closed["status"], "cancelled");
    assert_eq!(closed["closed_reason"], "duplicate");

    update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"closed_reason": "fixed"})),
    )
    .await
    .expect("reclassify");
    assert_eq!(
        get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-1")
            .await
            .expect("read")
            .status,
        Status::Done
    );

    update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"status": "cancelled"})),
    )
    .await
    .expect("cancel");
    let task = get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-1")
        .await
        .expect("read");
    assert_eq!(task.status, Status::Cancelled);
    assert_eq!(task.closed_reason, None);
}
