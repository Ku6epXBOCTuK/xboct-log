use super::*;
use xboct_log_core::TaskKey;

#[tokio::test]
async fn creates_a_task_with_the_node_defaults() {
    let db = open().await;
    let created = jsonv(
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({
                "project_id": "log",
                "title": "  Port create  ",
                "tags": ["Bug", " bug ", "docs"],
                "estimate": "M",
                "due_at": "2026-12-01"
            })),
        )
        .await
        .expect("create"),
    );

    assert_eq!(created["id"], "LOG-1");
    assert_eq!(created["title"], "Port create");
    assert_eq!(created["status"], "backlog");
    assert_eq!(created["priority"], "medium");
    assert_eq!(created["number"], 1);
    assert_eq!(created["tags"], json!(["bug", "docs"]));
    assert_eq!(created["estimate"], "M");
    assert_eq!(created["due_at"], "2026-12-01");
    assert_eq!(created["warnings"], json!([]));
    assert_eq!(created["description"], "");
    assert!(created["epic_id"].is_null());
}

#[tokio::test]
async fn rejects_the_same_inputs_as_node() {
    let db = open().await;
    let missing_title = create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "   "})),
    )
    .await
    .expect_err("title");
    assert_eq!(missing_title.message(), "task title is required");

    let bad_due = create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "x", "due_at": "tomorrow"})),
    )
    .await
    .expect_err("due");
    assert_eq!(bad_due.message(), "invalid due date: tomorrow");

    let blocked = create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "x", "blocked_reason": "wait"})),
    )
    .await
    .expect_err("blocked");
    assert_eq!(
        blocked.message(),
        "blocked_reason is only allowed on a blocked task"
    );
}

#[tokio::test]
async fn treats_a_blank_due_date_as_no_date_in_both_write_paths() {
    let db = open().await;
    let created = jsonv(
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({"project_id": "log", "title": "x", "due_at": "   "})),
        )
        .await
        .expect("create"),
    );
    assert!(created["due_at"].is_null());

    let dated = jsonv(
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({"project_id": "log", "title": "y", "due_at": "2026-12-01"})),
        )
        .await
        .expect("create dated"),
    );
    assert_eq!(dated["due_at"], "2026-12-01");

    let updated = jsonv(
        update_task(&db, &TaskKey::from("LOG-2"), patch(json!({"due_at": "  "})))
            .await
            .expect("update"),
    );
    assert!(updated["due_at"].is_null());
}

#[tokio::test]
async fn creates_a_new_tag_with_the_task() {
    let db = open().await;
    let created = jsonv(
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({"project_id": "log", "title": "x", "tags": ["perf"]})),
        )
        .await
        .expect("create"),
    );
    assert_eq!(created["tags"], json!(["perf"]));
    let dictionary =
        xboct_log_core::list_dictionary(&db, &xboct_log_core::Access::local().read_scope())
            .await
            .expect("dictionary");
    assert!(dictionary.iter().any(|tag| tag.tag.as_str() == "perf"));
}

#[tokio::test]
async fn updates_fields_and_records_a_revision() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "First", "description": "old body"})),
    )
    .await
    .expect("create");

    let updated = jsonv(
        update_task(
            &db,
            &TaskKey::from("LOG-1"),
            patch(json!({"status": "in-progress", "description": "new body", "priority": "high"})),
        )
        .await
        .expect("update"),
    );

    assert_eq!(updated["status"], "in-progress");
    assert_eq!(updated["priority"], "high");
    assert_eq!(updated["changes"][0]["field"], "status");
    assert_eq!(updated["warnings"], json!([]));

    let (body,): (String,) =
        sqlx::query_as("SELECT body FROM task_revisions WHERE field = 'description'")
            .fetch_one(db.pool())
            .await
            .expect("revision");
    assert_eq!(body, "old body");
}

#[tokio::test]
async fn rejects_an_empty_update() {
    let db = open().await;
    let error = update_task(&db, &TaskKey::from("LOG-1"), patch(json!({})))
        .await
        .expect_err("empty");
    assert!(error.message().starts_with("nothing to update:"));
}

#[tokio::test]
async fn closes_a_task_and_releases_its_blocked_links() {
    let db = open().await;
    for title in ["blocker", "waiting"] {
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({"project_id": "log", "title": title})),
        )
        .await
        .expect("create");
    }
    update_task(
        &db,
        &TaskKey::from("LOG-2"),
        patch(json!({"status": "blocked"})),
    )
    .await
    .expect("block");
    sqlx::query(
        "INSERT INTO task_links (source_task_id, target_task_id, link_type, created_at) SELECT source.id, target.id, 'blocks', '2026-01-01T00:00:00.000Z' FROM tasks source, tasks target WHERE source.id = (SELECT task_id FROM task_keys WHERE key = 'LOG-1') AND target.id = (SELECT task_id FROM task_keys WHERE key = 'LOG-2')",
    )
    .execute(db.pool())
    .await
    .expect("link");

    let closed = jsonv(
        close_task(&db, &TaskKey::from("LOG-1"), ClosedReason::Fixed)
            .await
            .expect("close"),
    );
    assert_eq!(closed["status"], "done");
    assert_eq!(closed["closed_reason"], "fixed");
    assert!(closed["closed_at"].is_string());
    assert_eq!(closed["released"][0]["task_id"], "LOG-2");
    assert_eq!(closed["released"][0]["changes"][0]["to"], "backlog");

    let blocked =
        xboct_log_core::get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-2")
            .await
            .expect("read");
    assert_eq!(blocked.status, Status::Backlog);
}

#[tokio::test]
async fn closes_the_epic_after_its_last_child() {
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

    let closed = jsonv(
        close_task(&db, &TaskKey::from("LOG-2"), ClosedReason::Fixed)
            .await
            .expect("close"),
    );
    assert_eq!(closed["closed_epic"]["id"], "LOG-1");
    assert_eq!(closed["closed_epic"]["status"], "done");

    let reopened = jsonv(
        update_task(
            &db,
            &TaskKey::from("LOG-2"),
            patch(json!({"status": "open"})),
        )
        .await
        .expect("reopen"),
    );
    assert_eq!(reopened["reopened_epic"]["id"], "LOG-1");
    assert_eq!(reopened["reopened_epic"]["status"], "open");
}

#[tokio::test]
async fn refuses_to_demote_an_epic_with_children() {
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

    let error = update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"is_epic": false})),
    )
    .await
    .expect_err("demote");
    assert_eq!(
        error.message(),
        "cannot demote an epic with 1 subtask(s): detach or move them first"
    );
}

#[tokio::test]
async fn warns_about_a_blocked_task_without_a_reason() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Waiting", "status": "blocked"})),
    )
    .await
    .expect("create");

    let task =
        xboct_log_core::get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-1")
            .await
            .expect("read");
    assert_eq!(task.status, Status::Blocked);
    let updated = jsonv(
        update_task(
            &db,
            &TaskKey::from("LOG-1"),
            patch(json!({"priority": "high"})),
        )
        .await
        .expect("update"),
    );
    assert_eq!(
        updated["warnings"][0],
        "task is blocked with no open blocker and no blocked_reason: set blocked_reason for a manual block outside the tracker, or add a blocker task"
    );
}

#[tokio::test]
async fn deletes_releases_restores_and_moves() {
    let db = open().await;
    let blocker = jsonv(
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({"project_id": "log", "title": "Blocker"})),
        )
        .await
        .expect("create blocker"),
    );
    let blocked = jsonv(
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({"project_id": "log", "title": "Blocked"})),
        )
        .await
        .expect("create blocked"),
    );
    assert_eq!(blocker["id"], "LOG-1");
    assert_eq!(blocked["id"], "LOG-2");

    sqlx::query(
        "INSERT INTO task_links (source_task_id, target_task_id, link_type, created_at) SELECT source.id, target.id, 'blocks', '2026-01-01T00:00:00.000Z' FROM tasks source, tasks target WHERE source.id = (SELECT task_id FROM task_keys WHERE key = 'LOG-1') AND target.id = (SELECT task_id FROM task_keys WHERE key = 'LOG-2')",
    )
    .execute(db.pool())
    .await
    .expect("link");
    sqlx::query(
        "UPDATE tasks SET status = 'blocked', blocked_from_status = 'backlog', blocked_reason = 'wait' WHERE id = (SELECT task_id FROM task_keys WHERE key = 'LOG-2')",
    )
    .execute(db.pool())
    .await
    .expect("block");

    let deleted = jsonv(
        delete_task(&db, &TaskKey::from("LOG-1"))
            .await
            .expect("delete"),
    );
    assert_eq!(deleted["id"], "LOG-1");
    assert!(deleted["deleted_at"].is_string());
    assert_eq!(deleted["changes"][0]["field"], "deleted_at");
    assert_eq!(deleted["changes"][1]["field"], "blocked_by");
    assert_eq!(deleted["changes"][1]["from"], json!([]));
    assert_eq!(deleted["changes"][1]["to"], json!([]));
    assert_eq!(deleted["released"][0]["task_id"], "LOG-2");
    assert_eq!(deleted["released"][0]["changes"][0]["field"], "blocked_by");
    assert_eq!(deleted["released"][0]["changes"][0]["to"], json!([]));

    let released = get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-2")
        .await
        .expect("read blocked");
    assert_eq!(released.status, Status::Blocked);
    assert_eq!(released.blocked_reason.as_deref(), Some("wait"));

    let restored = restore_task(&db, &TaskKey::from("LOG-1"))
        .await
        .expect("restore");
    assert!(restored.deleted_at.is_none());
    let conflict = restore_task(&db, &TaskKey::from("LOG-1"))
        .await
        .expect_err("restore live");
    assert_eq!(conflict.message(), "task LOG-1 is not deleted");

    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('spa', 'SPA', 'Spa', '2026-01-01T00:00:00.000Z')")
        .execute(db.pool())
        .await
        .expect("project");
    let moved = move_task(&db, &TaskKey::from("LOG-1"), "spa")
        .await
        .expect("move");
    assert_eq!(moved.id, "SPA-1");
    assert_eq!(moved.project_id, "spa");
    assert_eq!(moved.number.get(), 1);
}

#[tokio::test]
async fn detaches_epic_children_on_delete() {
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

    let deleted = jsonv(
        delete_task(&db, &TaskKey::from("LOG-1"))
            .await
            .expect("delete"),
    );
    let released = deleted["released"].as_array().expect("released");
    assert_eq!(released[0]["task_id"], "LOG-2");
    assert_eq!(released[0]["changes"][0]["field"], "epic_id");
    assert_eq!(released[0]["changes"][0]["to"], Value::Null);

    let child = get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-2")
        .await
        .expect("read child");
    assert!(child.epic_id.is_none());
}

#[tokio::test]
async fn blocks_a_child_created_in_an_epic_blocked_by_reason() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Epic", "is_epic": true})),
    )
    .await
    .expect("epic");
    update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"status": "blocked", "blocked_reason": "later"})),
    )
    .await
    .expect("block epic");

    let created = jsonv(
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({"project_id": "log", "title": "Child", "epic_id": "LOG-1"})),
        )
        .await
        .expect("child"),
    );
    assert_eq!(created["status"], "blocked");
    assert_eq!(created["blocked_by"], json!(["LOG-1"]));
    assert_eq!(created["warnings"], json!([]));

    let stored = jsonv(
        get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-2")
            .await
            .expect("read child"),
    );
    assert_eq!(stored["status"], "blocked");
    assert_eq!(stored["blocked_by"], json!(["LOG-1"]));
    assert!(stored["blocked_reason"].is_null());
    let (blocked_from,): (Option<String>,) = sqlx::query_as(
        "SELECT blocked_from_status FROM tasks
             WHERE id = (SELECT task_id FROM task_keys WHERE key = 'LOG-2')",
    )
    .fetch_one(db.pool())
    .await
    .expect("row");
    assert_eq!(blocked_from.as_deref(), Some("backlog"));

    update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"status": "open"})),
    )
    .await
    .expect("unblock epic");
    let released = jsonv(
        get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-2")
            .await
            .expect("read child"),
    );
    assert_eq!(released["status"], "backlog");
    assert_eq!(released["blocked_by"], json!(["LOG-1"]));
}

#[tokio::test]
async fn blocks_a_child_created_in_an_epic_blocked_by_a_task() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Blocker"})),
    )
    .await
    .expect("blocker");
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Epic", "is_epic": true})),
    )
    .await
    .expect("epic");
    add_blocker(&db, &TaskKey::from("LOG-2"), &TaskKey::from("LOG-1"))
        .await
        .expect("block epic");
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Child", "epic_id": "LOG-2"})),
    )
    .await
    .expect("child");

    let stored = jsonv(
        get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-3")
            .await
            .expect("read child"),
    );
    assert_eq!(stored["status"], "blocked");
    assert_eq!(stored["blocked_by"], json!(["LOG-2"]));

    close_task(&db, &TaskKey::from("LOG-1"), ClosedReason::Fixed)
        .await
        .expect("close blocker");
    let released = jsonv(
        get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-3")
            .await
            .expect("read child"),
    );
    assert_eq!(released["status"], "backlog");
}

#[tokio::test]
async fn keeps_a_child_of_an_open_epic_in_backlog() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Epic", "is_epic": true})),
    )
    .await
    .expect("epic");
    let created = jsonv(
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({"project_id": "log", "title": "Child", "epic_id": "LOG-1"})),
        )
        .await
        .expect("child"),
    );
    assert_eq!(created["status"], "backlog");
    assert_eq!(created["blocked_by"], json!([]));
    assert_eq!(created["warnings"], json!([]));
}

#[tokio::test]
async fn restores_the_requested_status_when_the_epic_unblocks() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Epic", "is_epic": true})),
    )
    .await
    .expect("epic");
    update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"status": "blocked", "blocked_reason": "later"})),
    )
    .await
    .expect("block epic");
    let created = jsonv(
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({
                "project_id": "log", "title": "Child", "epic_id": "LOG-1", "status": "open"
            })),
        )
        .await
        .expect("child"),
    );
    assert_eq!(created["status"], "blocked");
    let (blocked_from,): (Option<String>,) = sqlx::query_as(
        "SELECT blocked_from_status FROM tasks
             WHERE id = (SELECT task_id FROM task_keys WHERE key = 'LOG-2')",
    )
    .fetch_one(db.pool())
    .await
    .expect("row");
    assert_eq!(blocked_from.as_deref(), Some("open"));

    update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"status": "open"})),
    )
    .await
    .expect("unblock epic");
    let released = jsonv(
        get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-2")
            .await
            .expect("read child"),
    );
    assert_eq!(released["status"], "open");
}

#[tokio::test]
async fn does_not_warn_when_the_epic_is_the_blocker() {
    let db = open().await;
    create_task(
        &db,
        std::path::Path::new(""),
        new_task(json!({"project_id": "log", "title": "Epic", "is_epic": true})),
    )
    .await
    .expect("epic");
    update_task(
        &db,
        &TaskKey::from("LOG-1"),
        patch(json!({"status": "blocked", "blocked_reason": "later"})),
    )
    .await
    .expect("block epic");

    let created = jsonv(
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({
                "project_id": "log", "title": "Child", "epic_id": "LOG-1", "status": "blocked"
            })),
        )
        .await
        .expect("child"),
    );
    assert_eq!(created["warnings"], json!([]));
}

#[tokio::test]
async fn creates_files_and_links_with_the_task() {
    let db = open().await;
    let media = xboct_log_test_support::scratch_dir("create-extras");
    for title in ["A", "B", "C", "D", "E"] {
        create_task(
            &db,
            std::path::Path::new(""),
            new_task(json!({"project_id": "log", "title": title})),
        )
        .await
        .expect("target");
    }

    let created = create_task(
        &db,
        &media,
        new_task(json!({
            "project_id": "log",
            "title": "Composite",
            "attachments": [{"filename": "note.txt", "content_base64": "aGVsbG8="}],
            "links": [
                {"field": "blocked_by", "target": "LOG-1"},
                {"field": "blocks", "target": "LOG-2"},
                {"field": "relates_to", "target": "LOG-3"},
                {"field": "duplicates", "target": "LOG-4"},
                {"field": "duplicated_by", "target": "LOG-5"}
            ]
        })),
    )
    .await
    .expect("create");

    assert_eq!(created.attachments.len(), 1);
    assert_eq!(created.links.len(), 5);
    let stored = get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-6")
        .await
        .expect("stored");
    assert_eq!(stored.attachments_count, 1);
    assert_eq!(jsonv(&stored.blocked_by), json!(["LOG-1"]));
    assert_eq!(jsonv(&stored.blocks), json!(["LOG-2"]));
    assert_eq!(jsonv(&stored.relates_to), json!(["LOG-3"]));
    assert_eq!(jsonv(&stored.duplicates), json!(["LOG-4"]));
    assert_eq!(jsonv(&stored.duplicated_by), json!(["LOG-5"]));
    assert_eq!(std::fs::read_dir(&media).expect("media folder").count(), 1);
}

#[tokio::test]
async fn a_bad_link_rolls_back_the_task_and_the_file() {
    let db = open().await;
    let media = xboct_log_test_support::scratch_dir("create-rollback");

    let mut tx = db.begin().await.expect("transaction");
    let error = create_task(
        &mut tx,
        &media,
        new_task(json!({
            "project_id": "log",
            "title": "Rollback",
            "attachments": [{"filename": "note.txt", "content_base64": "aGVsbG8="}],
            "links": [{"field": "relates_to", "target": "LOG-999"}]
        })),
    )
    .await
    .expect_err("target");
    tx.rollback().await.expect("rollback");

    assert!(error.message().contains("LOG-999"));
    assert!(
        get_task(&db, &xboct_log_core::Access::local().read_scope(), "LOG-1")
            .await
            .is_err()
    );
    assert_eq!(std::fs::read_dir(&media).expect("media folder").count(), 0);
}

#[test]
fn rejects_bad_attachment_data_at_the_boundary() {
    let error = serde_json::from_value::<NewTask>(json!({
        "project_id": "log",
        "title": "Bad file",
        "attachments": [{"filename": "note.txt", "content_base64": "%%%"}]
    }))
    .expect_err("base64");
    assert!(error.to_string().contains("not valid base64"));
}

#[test]
fn rejects_non_canonical_attachment_base64() {
    for invalid in ["A=", "cGFyaXR5=", "cGFyaXR5==", "YR==", "aGVs bG8="] {
        let error = serde_json::from_value::<NewTask>(json!({
            "project_id": "log",
            "title": "Bad file",
            "attachments": [{"filename": "note.txt", "content_base64": invalid}]
        }))
        .expect_err("non-canonical base64");
        assert!(
            error.to_string().contains("not valid base64"),
            "{invalid}: {error}"
        );

        let error = xboct_log_core::NewTaskAttachment::from_base64("note.txt", invalid)
            .expect_err("non-canonical base64");
        assert!(
            error.message().contains("not valid base64"),
            "{invalid}: {error}"
        );
    }
}

#[test]
fn builds_a_validated_attachment_programmatically() {
    let attachment =
        xboct_log_core::NewTaskAttachment::from_base64("note.txt", "aGVsbG8=").expect("attachment");
    assert_eq!(attachment.filename(), "note.txt");
    assert_eq!(attachment.data(), b"hello");

    let error = xboct_log_core::NewTaskAttachment::from_base64("binary.exe", "aGVsbG8=")
        .expect_err("unsupported type");
    assert_eq!(
        error.message(),
        "the file type of binary.exe is not supported"
    );

    let error =
        xboct_log_core::NewTaskAttachment::from_base64("note.txt", "").expect_err("empty content");
    assert_eq!(error.message(), "the file is empty");
}

#[test]
fn link_mutation_keeps_the_create_link_shape() {
    let link: xboct_log_core::LinkMutation = serde_json::from_value(json!({
        "field": "relates_to",
        "target": "LOG-2"
    }))
    .expect("old link shape");
    assert_eq!(link.action, xboct_log_core::LinkAction::Add);
    assert_eq!(
        serde_json::to_value(&link).expect("serialize"),
        json!({"field": "relates_to", "target": "LOG-2"})
    );
}
