use super::*;
use crate::{
    ConflictReason, Db, DocumentIdRef, TaskKey, TaskListEntry, TaskUuid, resolve_document_id,
};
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
    assert_eq!(
        query_plans(
            &db,
            &crate::Access::local().read_scope(),
            &PlanQuery::default()
        )
        .await
        .expect("list")
        .len(),
        1
    );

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
    assert!(
        query_plans(
            &db,
            &crate::Access::local().read_scope(),
            &PlanQuery::default()
        )
        .await
        .expect("list")
        .is_empty()
    );
    assert_eq!(
        query_plans(
            &db,
            &crate::Access::local().read_scope(),
            &PlanQuery {
                deleted_only: Some(true),
                ..PlanQuery::default()
            }
        )
        .await
        .expect("deleted")
        .len(),
        1
    );

    restore_plan(&db, &plan.id).await.expect("restore");
    assert_eq!(
        query_plans(
            &db,
            &crate::Access::local().read_scope(),
            &PlanQuery::default()
        )
        .await
        .expect("list")
        .len(),
        1
    );
    assert!(
        query_plans(
            &db,
            &crate::Access::local().read_scope(),
            &PlanQuery {
                deleted_only: Some(true),
                ..PlanQuery::default()
            }
        )
        .await
        .expect("deleted")
        .is_empty()
    );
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
    assert_eq!(
        outcomes.iter().filter(|result| result.is_ok()).count(),
        1,
        "outcomes: {outcomes:?}"
    );
    let stale = outcomes.into_iter().find_map(Result::err).expect("loser");
    assert_eq!(stale.reason(), Some(ConflictReason::StaleVersion));

    let stored = get_plan(&db, &crate::Access::local().read_scope(), &plan.id)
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
    let counts = plan_counts(&db, &crate::Access::local().read_scope(), &plan.id)
        .await
        .expect("counts");
    assert_eq!(counts.tasks, 2);
    assert_eq!(counts.closed_tasks, 1);
    let listed = query_plans(
        &db,
        &crate::Access::local().read_scope(),
        &PlanQuery::default(),
    )
    .await
    .expect("all plans");
    let found = listed
        .iter()
        .find(|entry| entry.plan.id == plan.id)
        .expect("listed plan");
    assert_eq!(found.tasks_count, counts.tasks);
    assert_eq!(found.closed_tasks_count, counts.closed_tasks);

    let empty = create_plan(&db, "Empty", "", PlanStatus::Backlog)
        .await
        .expect("empty plan");
    assert_eq!(
        plan_counts(&db, &crate::Access::local().read_scope(), &empty.id)
            .await
            .expect("empty counts"),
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
    assert_eq!(
        require_plan(&db, &crate::Access::local().read_scope(), &key)
            .await
            .expect("key")
            .id,
        plan.id
    );
    assert_eq!(
        require_plan(&db, &crate::Access::local().read_scope(), &trimmed)
            .await
            .expect("trimmed")
            .id,
        plan.id
    );
    assert_eq!(
        require_plan(&db, &crate::Access::local().read_scope(), &plan.id)
            .await
            .expect("uuid")
            .id,
        plan.id
    );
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
    assert_eq!(
        list_plan_items(&db, &crate::Access::local().read_scope(), &key)
            .await
            .expect("items")
            .len(),
        1
    );
    assert_eq!(
        plan_counts(&db, &crate::Access::local().read_scope(), &key)
            .await
            .expect("counts")
            .tasks,
        1
    );
    remove_plan_item(&db, &key, &task_key)
        .await
        .expect("remove item by key");
    assert!(
        list_plan_items(&db, &crate::Access::local().read_scope(), &plan.id)
            .await
            .expect("items")
            .is_empty()
    );

    let document = create_document(&db, "log", DocumentKind::Adr, "ADR", "", None)
        .await
        .expect("document");
    let document_id = resolve_document_id(
        &db,
        &crate::Access::local().read_scope(),
        &DocumentIdRef::try_from(document.key.as_str()).expect("document key"),
    )
    .await
    .expect("document id");
    link_document_to_plan(&db, &key, &document_id)
        .await
        .expect("link by plan key");
    assert_eq!(
        documents_for_plan(&db, &crate::Access::local().read_scope(), &key)
            .await
            .expect("linked")
            .len(),
        1
    );
    unlink_document_from_plan(&db, &key, &document_id)
        .await
        .expect("unlink by plan key");
    assert!(
        documents_for_plan(&db, &crate::Access::local().read_scope(), &plan.id)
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
        require_plan(&db, &crate::Access::local().read_scope(), &renamed_key)
            .await
            .expect("new key")
            .id,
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

#[tokio::test]
async fn query_plans_filters_sorts_and_counts() {
    let db = open().await;
    let alpha = create_plan(&db, "Alpha", "", PlanStatus::Backlog)
        .await
        .expect("alpha");
    create_plan(&db, "Beta", "", PlanStatus::Active)
        .await
        .expect("beta");
    let gamma = create_plan(&db, "Gamma", "", PlanStatus::Done)
        .await
        .expect("gamma");
    create_plan(&db, "Привет", "", PlanStatus::Cancelled)
        .await
        .expect("unicode");

    fn names(plans: Vec<PlanWithCounts>) -> Vec<String> {
        plans.into_iter().map(|entry| entry.plan.name).collect()
    }

    assert_eq!(
        names(
            query_plans(
                &db,
                &crate::Access::local().read_scope(),
                &PlanQuery::default()
            )
            .await
            .expect("all")
        ),
        ["Alpha", "Beta", "Gamma", "Привет"]
    );
    assert_eq!(
        names(
            query_plans(
                &db,
                &crate::Access::local().read_scope(),
                &PlanQuery {
                    status: Some(crate::OneOrList::One(PlanStatus::Active)),
                    ..PlanQuery::default()
                }
            )
            .await
            .expect("status")
        ),
        ["Beta"]
    );
    assert_eq!(
        names(
            query_plans(
                &db,
                &crate::Access::local().read_scope(),
                &PlanQuery {
                    status: Some(crate::OneOrList::Many(vec![
                        PlanStatus::Backlog,
                        PlanStatus::Active
                    ])),
                    ..PlanQuery::default()
                }
            )
            .await
            .expect("statuses")
        ),
        ["Alpha", "Beta"]
    );
    assert_eq!(
        names(
            query_plans(
                &db,
                &crate::Access::local().read_scope(),
                &PlanQuery {
                    q: Some("ПРИВЕТ".into()),
                    ..PlanQuery::default()
                }
            )
            .await
            .expect("unicode q")
        ),
        ["Привет"]
    );
    assert_eq!(
        names(
            query_plans(
                &db,
                &crate::Access::local().read_scope(),
                &PlanQuery {
                    q: Some("pl-1".into()),
                    ..PlanQuery::default()
                }
            )
            .await
            .expect("key q")
        ),
        ["Alpha"]
    );
    assert_eq!(
        query_plans(
            &db,
            &crate::Access::local().read_scope(),
            &PlanQuery {
                q: Some("   ".into()),
                ..PlanQuery::default()
            }
        )
        .await
        .expect("blank q")
        .len(),
        4
    );
    assert_eq!(
        names(
            query_plans(
                &db,
                &crate::Access::local().read_scope(),
                &PlanQuery {
                    q: Some("a".into()),
                    status: Some(crate::OneOrList::One(PlanStatus::Active)),
                    ..PlanQuery::default()
                }
            )
            .await
            .expect("combined")
        ),
        ["Beta"]
    );

    let task = TaskUuid::generate();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, number, is_epic, title, status, priority, created_at, updated_at)
         VALUES (?, 'log', 1, 0, 'task', 'done', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
    )
    .bind(task.as_str())
    .execute(db.pool())
    .await
    .expect("task");
    add_plan_items(&db, &alpha.id, &[TaskKey::from("LOG-1")])
        .await
        .expect("member");
    let alpha = query_plans(
        &db,
        &crate::Access::local().read_scope(),
        &PlanQuery {
            q: Some("alpha".into()),
            ..PlanQuery::default()
        },
    )
    .await
    .expect("counts")
    .remove(0);
    assert_eq!(alpha.tasks_count, 1);
    assert_eq!(alpha.closed_tasks_count, 1);

    delete_plan(&db, &gamma.id).await.expect("delete");
    assert_eq!(
        query_plans(
            &db,
            &crate::Access::local().read_scope(),
            &PlanQuery::default()
        )
        .await
        .expect("active")
        .len(),
        3
    );
    assert_eq!(
        names(
            query_plans(
                &db,
                &crate::Access::local().read_scope(),
                &PlanQuery {
                    include_deleted: Some(true),
                    ..PlanQuery::default()
                }
            )
            .await
            .expect("with deleted")
        ),
        ["Alpha", "Beta", "Gamma", "Привет"]
    );
    assert_eq!(
        names(
            query_plans(
                &db,
                &crate::Access::local().read_scope(),
                &PlanQuery {
                    deleted_only: Some(true),
                    ..PlanQuery::default()
                }
            )
            .await
            .expect("deleted only")
        ),
        ["Gamma"]
    );
}

#[tokio::test]
async fn query_plan_items_filters_and_pages_members() {
    let db = open().await;
    let plan = create_plan(&db, "Roadmap", "", PlanStatus::Active)
        .await
        .expect("plan");
    let epic = TaskUuid::generate();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, number, is_epic, title, status, priority, created_at, updated_at)
         VALUES (?, 'log', 2, 1, 'epic', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
    )
    .bind(epic.as_str())
    .execute(db.pool())
    .await
    .expect("epic");
    let child = TaskUuid::generate();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, number, is_epic, epic_id, title, status, priority, created_at, updated_at)
         VALUES (?, 'log', 3, 0, ?, 'child', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
    )
    .bind(child.as_str())
    .bind(epic.as_str())
    .execute(db.pool())
    .await
    .expect("child");
    let done = TaskUuid::generate();
    sqlx::query(
        "INSERT INTO tasks (id, project_id, number, is_epic, title, status, priority, created_at, updated_at)
         VALUES (?, 'log', 4, 0, 'done', 'done', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
    )
    .bind(done.as_str())
    .execute(db.pool())
    .await
    .expect("done task");
    add_plan_items(
        &db,
        &plan.id,
        &[
            TaskKey::from("LOG-2"),
            TaskKey::from("LOG-3"),
            TaskKey::from("LOG-4"),
        ],
    )
    .await
    .expect("members");

    fn query(plan_id: &PlanId) -> PlanItemsQuery {
        PlanItemsQuery {
            plan_id: PlanIdRef::from(plan_id.clone()),
            unfinished: None,
            include_epics: None,
            limit: None,
            offset: None,
        }
    }
    fn keys(list: &crate::TaskList) -> Vec<String> {
        list.items
            .iter()
            .map(|item| match item {
                TaskListEntry::Full(task) => task.id.to_string(),
                TaskListEntry::Projected(view) => view.id.to_string(),
            })
            .collect()
    }

    let default = query_plan_items(&db, &crate::Access::local().read_scope(), &query(&plan.id))
        .await
        .expect("default");
    assert_eq!(keys(&default), ["LOG-3"]);
    assert_eq!(default.total, 1);
    assert_eq!(default.next_offset, None);

    let full = query_plan_items(
        &db,
        &crate::Access::local().read_scope(),
        &PlanItemsQuery {
            unfinished: Some(false),
            include_epics: Some(true),
            ..query(&plan.id)
        },
    )
    .await
    .expect("full");
    assert_eq!(full.total, 3);
    assert!(keys(&full).contains(&"LOG-2".to_string()));
    assert!(keys(&full).contains(&"LOG-4".to_string()));

    let first_page = query_plan_items(
        &db,
        &crate::Access::local().read_scope(),
        &PlanItemsQuery {
            unfinished: Some(false),
            include_epics: Some(true),
            limit: Some(2),
            ..query(&plan.id)
        },
    )
    .await
    .expect("first page");
    assert_eq!(first_page.size, 2);
    assert_eq!(first_page.next_offset, Some(2));

    let last_page = query_plan_items(
        &db,
        &crate::Access::local().read_scope(),
        &PlanItemsQuery {
            unfinished: Some(false),
            include_epics: Some(true),
            offset: Some(2),
            ..query(&plan.id)
        },
    )
    .await
    .expect("last page");
    assert_eq!(last_page.size, 1);
    assert_eq!(last_page.next_offset, None);
}
