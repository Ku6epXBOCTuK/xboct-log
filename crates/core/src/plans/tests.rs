use super::*;
use crate::{ConflictReason, DocumentIdRef, TaskKey, TaskUuid, resolve_document_id};
use xboct_log_test_support::scratch_dir;

async fn resolve(db: &Db, raw: &str) -> Result<PlanId> {
    resolve_plan_id(db, &PlanIdRef::try_from(raw)?).await
}

async fn open() -> Db {
    let db = Db::open(":memory:").await.expect("open");
    db.migrate().await.expect("migrate");
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(db.pool())
        .await
        .expect("project");
    db
}

#[test]
fn statuses_round_trip() {
    for status in PlanStatus::ALL {
        assert_eq!(PlanStatus::from_db(status.as_str()), Some(status));
    }
    assert_eq!(PlanStatus::from_db("open"), None);
}

#[tokio::test]
async fn creates_updates_and_soft_deletes_a_plan() {
    let db = open().await;
    let plan = create_plan(&db, "  Roadmap  ", "  notes  ", PlanStatus::Backlog)
        .await
        .expect("create");
    assert_eq!(plan.name, "Roadmap");
    assert_eq!(plan.description, "notes");
    assert_eq!(plan.status, PlanStatus::Backlog);
    assert!(plan.closed_at.is_none());
    assert_eq!(list_plans(&db).await.expect("list").len(), 1);

    let fresh = update_plan(
        &db,
        &plan.id,
        &PlanPatch {
            status: Some(PlanStatus::Done),
            ..PlanPatch::default()
        },
        Some(&plan.updated_at),
    )
    .await
    .expect("update");
    assert_eq!(fresh.status, PlanStatus::Done);
    assert!(fresh.closed_at.is_some());

    let stale = update_plan(&db, &plan.id, &PlanPatch::default(), Some(&plan.updated_at))
        .await
        .expect_err("stale update");
    assert_eq!(stale.kind(), crate::AppErrorKind::Conflict);
    assert_eq!(stale.reason(), Some(ConflictReason::StaleVersion));

    delete_plan(&db, &plan.id).await.expect("delete");
    assert!(list_plans(&db).await.expect("list").is_empty());
    assert_eq!(list_deleted_plans(&db).await.expect("deleted").len(), 1);

    restore_plan(&db, &plan.id).await.expect("restore");
    assert_eq!(list_plans(&db).await.expect("list").len(), 1);
    assert!(list_deleted_plans(&db).await.expect("deleted").is_empty());
}

#[tokio::test]
async fn a_parallel_update_with_one_version_has_one_loser() {
    let db = Db::open(scratch_dir("plan-version").join("tasks.db"))
        .await
        .expect("open");
    db.migrate().await.expect("migrate");
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(db.pool())
        .await
        .expect("project");
    let plan = create_plan(&db, "Roadmap", "", PlanStatus::Backlog)
        .await
        .expect("create");

    let first = PlanPatch {
        name: Some("First".into()),
        ..PlanPatch::default()
    };
    let second = PlanPatch {
        name: Some("Second".into()),
        ..PlanPatch::default()
    };
    let (left, right) = tokio::join!(
        update_plan(&db, &plan.id, &first, Some(&plan.updated_at)),
        update_plan(&db, &plan.id, &second, Some(&plan.updated_at)),
    );
    let outcomes = [left, right];
    assert_eq!(outcomes.iter().filter(|result| result.is_ok()).count(), 1);
    let stale = outcomes.into_iter().find_map(Result::err).expect("loser");
    assert_eq!(stale.reason(), Some(ConflictReason::StaleVersion));

    let stored = get_plan(&db, &plan.id)
        .await
        .expect("stored")
        .expect("plan");
    assert!(stored.updated_at > plan.updated_at);
    assert!(["First", "Second"].contains(&stored.name.as_str()));
}

#[tokio::test]
async fn counts_tasks_and_epics_separately() {
    let db = open().await;
    let plan = create_plan(&db, "Release", "", PlanStatus::Active)
        .await
        .expect("create");
    for (index, (_key, is_epic, status)) in [
        ("LOG-1", 0, "open"),
        ("LOG-2", 0, "done"),
        ("LOG-3", 1, "done"),
    ]
    .into_iter()
    .enumerate()
    {
        let uuid = TaskUuid::generate();
        sqlx::query(
            "INSERT INTO tasks (id, project_id, number, is_epic, title, status, priority, created_at, updated_at)
             VALUES (?, 'log', ?, ?, 't', ?, 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .bind(uuid.as_str())
        .bind(index as i64 + 1)
        .bind(is_epic)
        .bind(status)
        .execute(db.pool())
        .await
        .expect("task");
        sqlx::query(
            "INSERT INTO plan_positions (plan_id, task_id, position, is_root) VALUES (?, ?, ?, 1)",
        )
        .bind(plan.id.as_str())
        .bind(uuid.as_str())
        .bind(1024)
        .execute(db.pool())
        .await
        .expect("item");
    }
    let counts = plan_counts(&db, &plan.id).await.expect("counts");
    assert_eq!(counts.tasks, 2);
    assert_eq!(counts.closed_tasks, 1);
    assert_eq!(
        count_plan_items(&db)
            .await
            .expect("all counts")
            .get(&plan.id),
        Some(&counts)
    );

    let empty = create_plan(&db, "Empty", "", PlanStatus::Backlog)
        .await
        .expect("empty plan");
    assert_eq!(
        plan_counts(&db, &empty.id).await.expect("empty counts"),
        PlanCounts::default()
    );
}

#[tokio::test]
async fn plan_keys_are_accepted_everywhere() {
    use crate::{
        DocumentKind, add_plan_items, create_document, documents_for_plan, link_document_to_plan,
        list_plan_items, remove_plan_item, unlink_document_from_plan,
    };

    let db = open().await;
    let plan = create_plan(&db, "Roadmap", "", PlanStatus::Active)
        .await
        .expect("create");
    assert_eq!((plan.key.as_str(), plan.number), ("PL-1", 1));
    let key = resolve(&db, "PL-1").await.expect("key");
    let trimmed = resolve(&db, " pl-1 ").await.expect("trimmed key");
    assert_eq!(require_plan(&db, &key).await.expect("key").id, plan.id);
    assert_eq!(
        require_plan(&db, &trimmed).await.expect("trimmed").id,
        plan.id
    );
    assert_eq!(require_plan(&db, &plan.id).await.expect("uuid").id, plan.id);
    assert_eq!(
        resolve(&db, "1").await.expect_err("bare number").kind(),
        crate::AppErrorKind::Validation
    );
    assert_eq!(
        resolve(&db, "LOG-1")
            .await
            .expect_err("other prefix")
            .kind(),
        crate::AppErrorKind::Validation
    );
    assert_eq!(
        resolve(&db, "PL-99").await.expect_err("unknown key").kind(),
        crate::AppErrorKind::NotFound
    );

    let uuid = TaskUuid::generate();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, number, title, status, priority, created_at, updated_at)
         VALUES (?, 'log', 1, 'Task', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
    )
    .bind(uuid.as_str())
    .execute(db.pool())
    .await
    .expect("task");
    let task_key = TaskKey::parse("LOG-1").expect("task key");
    add_plan_items(&db, &key, std::slice::from_ref(&task_key))
        .await
        .expect("add item by key");
    assert_eq!(list_plan_items(&db, &key).await.expect("items").len(), 1);
    assert_eq!(plan_counts(&db, &key).await.expect("counts").tasks, 1);
    remove_plan_item(&db, &key, &task_key)
        .await
        .expect("remove item by key");
    assert!(
        list_plan_items(&db, &plan.id)
            .await
            .expect("items")
            .is_empty()
    );

    let document = create_document(&db, "log", DocumentKind::Adr, "ADR", "", None)
        .await
        .expect("document");
    let document_id = resolve_document_id(
        &db,
        &DocumentIdRef::try_from(document.key.as_str()).expect("document key"),
    )
    .await
    .expect("document id");
    link_document_to_plan(&db, &key, &document_id)
        .await
        .expect("link by plan key");
    assert_eq!(
        documents_for_plan(&db, &key).await.expect("linked").len(),
        1
    );
    unlink_document_from_plan(&db, &key, &document_id)
        .await
        .expect("unlink by plan key");
    assert!(
        documents_for_plan(&db, &plan.id)
            .await
            .expect("linked")
            .is_empty()
    );
    let _ = document;

    let renamed = update_plan(
        &db,
        &key,
        &PlanPatch {
            key: Some("pl-7".into()),
            ..PlanPatch::default()
        },
        None,
    )
    .await
    .expect("rename key");
    assert_eq!(renamed.key, "PL-7");
    let renamed_key = resolve(&db, "PL-7").await.expect("new key");
    assert_eq!(
        require_plan(&db, &renamed_key).await.expect("new key").id,
        plan.id
    );
    assert_eq!(
        resolve(&db, "PL-1").await.expect_err("old key").kind(),
        crate::AppErrorKind::NotFound
    );

    let other = create_plan(&db, "Other", "", PlanStatus::Backlog)
        .await
        .expect("other");
    assert_eq!(other.key, "PL-8");
    assert_eq!(
        update_plan(
            &db,
            &other.id,
            &PlanPatch {
                key: Some("PL-7".into()),
                ..PlanPatch::default()
            },
            None,
        )
        .await
        .expect_err("duplicate key")
        .kind(),
        crate::AppErrorKind::Conflict
    );

    delete_plan(&db, &renamed_key).await.expect("delete by key");
    restore_plan(&db, &renamed_key)
        .await
        .expect("restore by key");
    delete_plan(&db, &renamed_key).await.expect("delete again");
    let next = create_plan(&db, "Next", "", PlanStatus::Backlog)
        .await
        .expect("next");
    assert_eq!(next.key, "PL-9");
}
