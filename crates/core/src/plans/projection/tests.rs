use super::*;
use crate::{AppErrorKind, Db, PlanStatus, TaskUuid, add_plan_items, create_plan, update_task};

async fn open() -> Db {
    let db = Db::open(":memory:").await.expect("open");
    db.migrate().await.expect("migrate");
    for (id, prefix) in [("log", "LOG"), ("spa", "SPA")] {
        sqlx::query(
            "INSERT INTO projects (id, prefix, name, created_at) VALUES (?, ?, ?, '2026-01-01T00:00:00.000Z')",
        )
        .bind(id)
        .bind(prefix)
        .bind(id)
        .execute(db.pool())
        .await
        .expect("project");
    }
    for (_key, project, number, is_epic) in [
        ("LOG-1", "log", 1, 0),
        ("LOG-2", "log", 2, 1),
        ("LOG-3", "log", 3, 0),
        ("LOG-10", "log", 10, 0),
        ("SPA-1", "spa", 1, 0),
    ] {
        let uuid = TaskUuid::generate();
        sqlx::query(
            "INSERT INTO tasks (id, project_id, number, is_epic, title, status, priority, created_at, updated_at)
             VALUES (?, ?, ?, ?, 'task', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .bind(uuid.as_str())
        .bind(project)
        .bind(number)
        .bind(is_epic)
        .execute(db.pool())
        .await
        .expect("task");
    }
    db
}

async fn link(db: &Db, blocker: &str, blocked: &str) {
    sqlx::query(
        "INSERT INTO task_links (source_task_id, target_task_id, link_type, created_at)
         SELECT source.id, target.id, 'blocks', '2026-01-01T00:00:00.000Z'
         FROM tasks source, tasks target
         WHERE source.id = (SELECT task_id FROM task_keys WHERE key = ?)
           AND target.id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(blocker)
    .bind(blocked)
    .execute(db.pool())
    .await
    .expect("link");
}

async fn make_child(db: &Db, number: i64, epic: &str) {
    let epic_id: (String,) = sqlx::query_as(
        "SELECT id FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(epic)
    .fetch_one(db.pool())
    .await
    .expect("epic");
    let uuid = TaskUuid::generate();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, number, is_epic, epic_id, title, status, priority, created_at, updated_at)
         VALUES (?, 'log', ?, 0, ?, 'child', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
    )
    .bind(uuid.as_str())
    .bind(number)
    .bind(&epic_id.0)
    .execute(db.pool())
    .await
    .expect("child");
}

#[tokio::test]
async fn epic_children_and_blockers_join_the_plan_in_order() {
    let db = open().await;
    let epic: (String,) = sqlx::query_as(
        "SELECT id FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = 'LOG-2')",
    )
    .fetch_one(db.pool())
    .await
    .expect("epic");
    for key in ["LOG-1", "LOG-3"] {
        sqlx::query(
            "UPDATE tasks SET epic_id = ?
             WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
        )
        .bind(&epic.0)
        .bind(key)
        .execute(db.pool())
        .await
        .expect("child");
    }
    link(&db, "SPA-1", "LOG-3").await;

    let plan = create_plan(&db, "Roadmap", "", PlanStatus::Active)
        .await
        .expect("plan");
    add_plan_items(&db, &plan.id, &[TaskKey::parse("LOG-2").expect("key")])
        .await
        .expect("root");

    let order = PlanOrder::load(&db, &plan.id).await.expect("order");
    assert_eq!(
        order.into_keys(),
        ["SPA-1", "LOG-1", "LOG-3", "LOG-2"].map(|key| TaskKey::parse(key).expect("key"))
    );
}

#[tokio::test]
async fn a_new_child_joins_without_a_new_root() {
    let db = open().await;
    let plan = create_plan(&db, "Roadmap", "", PlanStatus::Active)
        .await
        .expect("plan");
    add_plan_items(&db, &plan.id, &[TaskKey::parse("LOG-2").expect("key")])
        .await
        .expect("root");
    let epic: (String,) = sqlx::query_as(
        "SELECT id FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = 'LOG-2')",
    )
    .fetch_one(db.pool())
    .await
    .expect("epic");
    let child = TaskUuid::generate();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, number, is_epic, epic_id, title, status, priority, created_at, updated_at)
         VALUES (?, 'log', 5, 0, ?, 'child', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
    )
    .bind(child.as_str())
    .bind(&epic.0)
    .execute(db.pool())
    .await
    .expect("child");

    let order = PlanOrder::load(&db, &plan.id).await.expect("order");
    assert_eq!(order.keys().count(), 2);
    assert!(order.keys().any(|key| key.as_str() == "LOG-5"));
    assert_eq!(
        crate::list_plan_roots(&db, &crate::Access::local().read_scope(), &plan.id)
            .await
            .expect("roots")
            .len(),
        1
    );
}

#[tokio::test]
async fn closing_a_blocker_does_not_change_the_order() {
    let db = open().await;
    link(&db, "SPA-1", "LOG-1").await;
    let plan = create_plan(&db, "Roadmap", "", PlanStatus::Active)
        .await
        .expect("plan");
    add_plan_items(&db, &plan.id, &[TaskKey::parse("LOG-1").expect("key")])
        .await
        .expect("root");

    let before = PlanOrder::load(&db, &plan.id).await.expect("order");
    update_task(
        &db,
        &crate::TaskKey::from("SPA-1"),
        crate::TaskPatch {
            status: Some(crate::Status::Done),
            ..Default::default()
        },
    )
    .await
    .expect("close blocker");
    let after = PlanOrder::load(&db, &plan.id).await.expect("order");
    assert_eq!(before, after);
}

#[tokio::test]
async fn rejects_a_blocking_cycle() {
    let db = open().await;
    let plan = create_plan(&db, "Roadmap", "", PlanStatus::Active)
        .await
        .expect("plan");
    add_plan_items(&db, &plan.id, &[TaskKey::parse("LOG-1").expect("key")])
        .await
        .expect("root");
    link(&db, "LOG-1", "LOG-3").await;
    link(&db, "LOG-3", "LOG-1").await;

    let error = PlanOrder::load(&db, &plan.id).await.expect_err("cycle");
    assert_eq!(error.kind(), AppErrorKind::Validation);
}

#[tokio::test]
async fn adding_the_same_root_twice_keeps_one_root() {
    let db = open().await;
    let plan = create_plan(&db, "Roadmap", "", PlanStatus::Active)
        .await
        .expect("plan");
    let key = TaskKey::parse("LOG-1").expect("key");
    add_plan_items(&db, &plan.id, std::slice::from_ref(&key))
        .await
        .expect("first");
    add_plan_items(&db, &plan.id, &[key.clone(), key])
        .await
        .expect("repeat");

    assert_eq!(
        crate::list_plan_roots(&db, &crate::Access::local().read_scope(), &plan.id)
            .await
            .expect("roots")
            .len(),
        1
    );
    assert_eq!(
        PlanOrder::load(&db, &plan.id)
            .await
            .expect("order")
            .keys()
            .count(),
        1
    );
}

#[tokio::test]
async fn numeric_keys_break_ties_before_the_raw_key_text() {
    let db = open().await;
    let epic_id: (String,) = sqlx::query_as(
        "SELECT id FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind("LOG-2")
    .fetch_one(db.pool())
    .await
    .expect("epic");
    for key in ["LOG-10", "LOG-3"] {
        sqlx::query(
            "UPDATE tasks SET epic_id = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
        )
        .bind(&epic_id.0)
        .bind(key)
        .execute(db.pool())
        .await
        .expect("child");
    }

    let plan = create_plan(&db, "Roadmap", "", PlanStatus::Active)
        .await
        .expect("plan");
    add_plan_items(&db, &plan.id, &[TaskKey::parse("LOG-2").expect("key")])
        .await
        .expect("root");

    assert_eq!(
        PlanOrder::load(&db, &plan.id)
            .await
            .expect("order")
            .into_keys(),
        ["LOG-3", "LOG-10", "LOG-2"].map(|key| TaskKey::parse(key).expect("key"))
    );
}

#[tokio::test]
async fn a_new_child_lands_before_the_next_root_and_before_its_epic() {
    let db = open().await;
    let epic_id: (String,) = sqlx::query_as(
        "SELECT id FROM tasks WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind("LOG-2")
    .fetch_one(db.pool())
    .await
    .expect("epic");
    sqlx::query(
        "UPDATE tasks SET epic_id = ? WHERE id = (SELECT task_id FROM task_keys WHERE key = ?)",
    )
    .bind(&epic_id.0)
    .bind("LOG-1")
    .execute(db.pool())
    .await
    .expect("child");
    let plan = create_plan(&db, "Roadmap", "", PlanStatus::Active)
        .await
        .expect("plan");
    add_plan_items(
        &db,
        &plan.id,
        &[
            TaskKey::parse("LOG-2").expect("key"),
            TaskKey::parse("LOG-3").expect("key"),
        ],
    )
    .await
    .expect("roots");
    assert_eq!(
        PlanOrder::load(&db, &plan.id)
            .await
            .expect("order")
            .into_keys(),
        ["LOG-1", "LOG-2", "LOG-3"].map(|key| TaskKey::parse(key).expect("key"))
    );

    make_child(&db, 11, "LOG-2").await;
    assert_eq!(
        PlanOrder::load(&db, &plan.id)
            .await
            .expect("order")
            .into_keys(),
        ["LOG-1", "LOG-11", "LOG-2", "LOG-3"].map(|key| TaskKey::parse(key).expect("key"))
    );
}
