use super::*;

#[tokio::test]
async fn records_activity_and_publishes_a_change_for_commands() {
    let ctx = context().await;
    let mut receiver = ctx.events.subscribe();
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();

    sqlx::query("INSERT INTO tags (name, archived, created_at) VALUES ('api', 0, '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();

    let created = dispatch(
        &ctx,
        "tasks_create",
        json!({"project_id": "log", "title": "First", "status": "open", "tags": ["api"]}),
    )
    .await
    .unwrap();
    let task_id = created["id"].as_str().unwrap().to_string();

    assert_eq!(
        receiver.try_recv(),
        Ok(xboct_log_core::ChangeEvent {
            seq: 1,
            entity: Entity::Tasks,
            op: "tasks_create".into(),
            source: ActivitySource::Ui,
            client: None,
        })
    );

    let row: (String, String, String, String, String, String) = sqlx::query_as(
        "SELECT source, op, entity, entity_id, entity_task_id, fields FROM activity",
    )
    .fetch_one(ctx.db.pool())
    .await
    .unwrap();
    assert_eq!(row.0, "ui");
    assert_eq!(row.1, "tasks_create");
    assert_eq!(row.2, "task");
    assert_eq!(row.3, task_id);
    assert!(
        !row.4.is_empty(),
        "entity_task_id is resolved from the task key"
    );
    assert_eq!(row.5, r#"["status","tags"]"#);

    dispatch(&ctx, "tasks_list", json!({})).await.unwrap();
    assert_eq!(
        receiver.try_recv(),
        Err(tokio::sync::broadcast::error::TryRecvError::Empty)
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM activity")
        .fetch_one(ctx.db.pool())
        .await
        .unwrap();
    assert_eq!(count, 1);

    let failed = dispatch(
        &ctx,
        "tasks_close",
        json!({"task_id": "LOG-404", "reason": "fixed"}),
    )
    .await
    .unwrap_err();
    assert_eq!(failed.kind(), AppErrorKind::NotFound);
    assert_eq!(
        receiver.try_recv(),
        Err(tokio::sync::broadcast::error::TryRecvError::Empty)
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM activity")
        .fetch_one(ctx.db.pool())
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn a_failed_activity_write_rolls_back_the_change() {
    let ctx = context().await;
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    sqlx::query("CREATE TRIGGER reject_activity BEFORE INSERT ON activity BEGIN SELECT RAISE(ABORT, 'activity denied'); END")
        .execute(ctx.db.pool())
        .await
        .unwrap();

    assert!(
        dispatch(
            &ctx,
            "tasks_create",
            json!({"project_id": "log", "title": "Rolled back"})
        )
        .await
        .is_err()
    );

    let tasks: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks")
        .fetch_one(ctx.db.pool())
        .await
        .unwrap();
    assert_eq!(tasks, 0);
    let receipts: i64 = sqlx::query_scalar("SELECT count(*) FROM idempotency_receipt")
        .fetch_one(ctx.db.pool())
        .await
        .unwrap();
    assert_eq!(receipts, 0);
}

#[tokio::test]
async fn a_failed_receipt_write_rolls_back_the_change() {
    let ctx = context().await;
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    sqlx::query("CREATE TRIGGER reject_receipt BEFORE INSERT ON idempotency_receipt BEGIN SELECT RAISE(ABORT, 'receipt denied'); END")
        .execute(ctx.db.pool())
        .await
        .unwrap();

    assert!(
        dispatch(
            &ctx,
            "tasks_create",
            json!({"project_id": "log", "title": "Rolled back"})
        )
        .await
        .is_err()
    );

    let tasks: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks")
        .fetch_one(ctx.db.pool())
        .await
        .unwrap();
    assert_eq!(tasks, 0);
    let activity: i64 = sqlx::query_scalar("SELECT count(*) FROM activity")
        .fetch_one(ctx.db.pool())
        .await
        .unwrap();
    assert_eq!(activity, 0);
}

#[tokio::test]
async fn a_batch_commits_all_of_its_items_in_one_transaction() {
    let ctx = context().await;
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();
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

    assert!(
        dispatch(
            &ctx,
            "tasks_create_many",
            json!({"items": [
                {"project_id": "log", "title": "First"},
                {"project_id": "log", "title": "Second"}
            ]})
        )
        .await
        .is_err()
    );

    let tasks: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks")
        .fetch_one(ctx.db.pool())
        .await
        .unwrap();
    assert_eq!(tasks, 0);
}

#[tokio::test]
async fn tasks_update_applies_links_and_records_them_in_one_change() {
    let ctx = context().await;
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    let first = dispatch(
        &ctx,
        "tasks_create",
        json!({"project_id": "log", "title": "First"}),
    )
    .await
    .unwrap();
    let second = dispatch(
        &ctx,
        "tasks_create",
        json!({"project_id": "log", "title": "Second"}),
    )
    .await
    .unwrap();
    let first_id = first["id"].as_str().unwrap();
    let second_id = second["id"].as_str().unwrap();

    let updated = dispatch(
        &ctx,
        "tasks_update",
        json!({
            "task_id": first_id,
            "status": "in-progress",
            "links": [{"field": "relates_to", "target": second_id}]
        }),
    )
    .await
    .unwrap();
    assert_eq!(updated["relates_to"], json!([second_id]));

    let fields: String =
        sqlx::query_scalar("SELECT fields FROM activity WHERE op = 'tasks_update'")
            .fetch_one(ctx.db.pool())
            .await
            .unwrap();
    assert_eq!(fields, r#"["status","relates_to"]"#);

    let removed = dispatch(
        &ctx,
        "tasks_update",
        json!({
            "task_id": first_id,
            "links": [{"field": "relates_to", "target": second_id, "action": "remove"}]
        }),
    )
    .await
    .unwrap();
    assert_eq!(removed["relates_to"], json!([]));
}

#[tokio::test]
async fn tasks_update_rejects_a_flat_link_field() {
    let ctx = context().await;
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    let created = dispatch(
        &ctx,
        "tasks_create",
        json!({"project_id": "log", "title": "First"}),
    )
    .await
    .unwrap();
    let error = dispatch(
        &ctx,
        "tasks_update",
        json!({"task_id": created["id"], "relates_to": ["LOG-2"]}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Validation);
}

#[tokio::test]
async fn keeps_the_client_of_the_call_on_the_change() {
    let mut ctx = context().await;
    ctx.meta.client = Some("tab-7".to_string());
    let mut receiver = ctx.events.subscribe();
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();

    dispatch(
        &ctx,
        "tasks_create",
        json!({"project_id": "log", "title": "First"}),
    )
    .await
    .unwrap();

    let event = receiver.try_recv().unwrap();
    assert_eq!(event.client.as_deref(), Some("tab-7"));
    let client: Option<String> = sqlx::query_scalar("SELECT client FROM activity")
        .fetch_one(ctx.db.pool())
        .await
        .unwrap();
    assert_eq!(client.as_deref(), Some("tab-7"));
}

#[tokio::test]
async fn records_attachment_activity_and_clears_it_on_restore() {
    let media = xboct_log_test_support::scratch_dir("dispatch-attachments");
    let ctx = media_context(&media).await;
    let mut receiver = ctx.events.subscribe();
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    dispatch(
        &ctx,
        "tasks_create",
        json!({"project_id": "log", "title": "First"}),
    )
    .await
    .unwrap();
    while receiver.try_recv().is_ok() {}

    let added = dispatch(
        &ctx,
        "attachments_add",
        json!({"task_id": "LOG-1", "filename": "note.txt", "content_base64": "aGVsbG8="}),
    )
    .await
    .expect("add");
    let id = added["item"]["id"].as_str().unwrap().to_string();
    let deleted = dispatch(&ctx, "attachments_delete", json!({"attachment_id": id}))
        .await
        .expect("delete");
    assert!(deleted["deleted_at"].is_string());
    let restored = dispatch(&ctx, "attachments_restore", json!({"attachment_id": id}))
        .await
        .expect("restore");
    assert_eq!(restored["deleted_at"], serde_json::Value::Null);

    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT op, changes FROM activity WHERE op LIKE 'attachments_%' ORDER BY id",
    )
    .fetch_all(ctx.db.pool())
    .await
    .unwrap();
    let ops: Vec<&str> = rows.iter().map(|row| row.0.as_str()).collect();
    assert_eq!(
        ops,
        vec![
            "attachments_add",
            "attachments_delete",
            "attachments_restore"
        ]
    );
    assert!(rows[0].1.contains("\"to\":\"note.txt\""), "{}", rows[0].1);
    assert!(rows[1].1.contains("\"from\":\"note.txt\""), "{}", rows[1].1);
    assert!(rows[2].1.contains("\"to\":\"note.txt\""), "{}", rows[2].1);
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM activity")
            .fetch_one(ctx.db.pool())
            .await
            .unwrap(),
        4
    );
    let _ = std::fs::remove_dir_all(&media);
}

#[tokio::test]
async fn records_files_and_links_in_the_creation_activity() {
    let media = xboct_log_test_support::scratch_dir("dispatch-create-extras");
    let ctx = media_context(&media).await;
    let mut receiver = ctx.events.subscribe();
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    dispatch(
        &ctx,
        "tasks_create",
        json!({"project_id": "log", "title": "Target"}),
    )
    .await
    .unwrap();
    while receiver.try_recv().is_ok() {}

    let created = dispatch(
        &ctx,
        "tasks_create",
        json!({
            "project_id": "log",
            "title": "Composite",
            "attachments": [{"filename": "note.txt", "content_base64": "aGVsbG8="}],
            "links": [{"field": "relates_to", "target": "LOG-1"}]
        }),
    )
    .await
    .expect("create");
    assert_eq!(created["attachments"].as_array().unwrap().len(), 1);
    assert_eq!(created["links"].as_array().unwrap().len(), 1);
    assert!(receiver.try_recv().is_ok());
    assert!(receiver.try_recv().is_err());

    let fields: Vec<String> = sqlx::query_scalar("SELECT fields FROM activity ORDER BY id")
        .fetch_all(ctx.db.pool())
        .await
        .unwrap();
    let composite = &fields[1..];
    assert!(
        composite.iter().any(|entry| entry.contains("relates_to")),
        "{composite:?}"
    );
    assert!(
        composite.iter().any(|entry| entry.contains("attachments")),
        "{composite:?}"
    );
    let _ = std::fs::remove_dir_all(&media);
}

#[tokio::test]
async fn records_the_epic_blocker_in_the_creation_activity() {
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
    let epic_id = epic["id"].as_str().unwrap();
    dispatch(
        &ctx,
        "tasks_update",
        json!({"task_id": epic_id, "status": "blocked", "blocked_reason": "later"}),
    )
    .await
    .unwrap();

    let child = dispatch(
        &ctx,
        "tasks_create",
        json!({"project_id": "log", "title": "Child", "epic_id": epic_id}),
    )
    .await
    .unwrap();
    assert_eq!(child["status"], "blocked");
    assert_eq!(child["blocked_by"], json!([epic_id]));

    let fields: String = sqlx::query_scalar(
        "SELECT fields FROM activity WHERE op = 'tasks_create' AND entity_id = ?",
    )
    .bind(child["id"].as_str().unwrap())
    .fetch_one(ctx.db.pool())
    .await
    .unwrap();
    let fields: Vec<String> = serde_json::from_str(&fields).unwrap();
    assert!(fields.contains(&"epic_id".to_string()));
    assert!(fields.contains(&"status".to_string()));
    assert!(fields.contains(&"blocked_by".to_string()));
}

#[tokio::test]
async fn records_the_manual_reason_in_the_creation_activity() {
    let ctx = context().await;
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    let created = dispatch(
        &ctx,
        "tasks_create",
        json!({
            "project_id": "log",
            "title": "Waiting",
            "status": "blocked",
            "blocked_reason": "vendor answer"
        }),
    )
    .await
    .unwrap();

    let row: (String, String) = sqlx::query_as(
        "SELECT fields, changes FROM activity WHERE op = 'tasks_create' AND entity_id = ?",
    )
    .bind(created["id"].as_str().unwrap())
    .fetch_one(ctx.db.pool())
    .await
    .unwrap();
    let fields: Vec<String> = serde_json::from_str(&row.0).unwrap();
    assert!(fields.contains(&"blocked_reason".to_string()));
    let changes: Vec<serde_json::Value> = serde_json::from_str(&row.1).unwrap();
    assert_eq!(changes[0]["field"], "blocked_reason");
    assert_eq!(changes[0]["from"], serde_json::Value::Null);
    assert_eq!(changes[0]["to"], "vendor answer");
}

fn contains_files(directory: &std::path::Path) -> bool {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        path.is_file() || (path.is_dir() && contains_files(&path))
    })
}

#[tokio::test]
async fn failed_activity_insert_rolls_back_attachment_files() {
    let media = xboct_log_test_support::scratch_dir("dispatch-activity-failure");
    let ctx = media_context(&media).await;
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(ctx.db.pool())
        .await
        .unwrap();
    sqlx::query(
        "CREATE TRIGGER fail_activity BEFORE INSERT ON activity
         BEGIN SELECT RAISE(ABORT, 'activity failed'); END;",
    )
    .execute(ctx.db.pool())
    .await
    .unwrap();

    let error = dispatch(
        &ctx,
        "tasks_create",
        json!({
            "project_id": "log",
            "title": "No files after failure",
            "attachments": [{"filename": "note.txt", "content_base64": "aGVsbG8="}]
        }),
    )
    .await
    .expect_err("activity insert must fail");

    assert!(error.message().contains("activity failed"), "{error}");
    let tasks: i64 = sqlx::query_scalar("SELECT count(*) FROM tasks")
        .fetch_one(ctx.db.pool())
        .await
        .unwrap();
    let attachments: i64 = sqlx::query_scalar("SELECT count(*) FROM task_attachments")
        .fetch_one(ctx.db.pool())
        .await
        .unwrap();
    assert_eq!(tasks, 0);
    assert_eq!(attachments, 0);
    assert!(!contains_files(&media));
    let _ = std::fs::remove_dir_all(&media);
}
