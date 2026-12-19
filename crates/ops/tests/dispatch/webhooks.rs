use super::*;
use serde_json::Value;
use xboct_log_core::{
    Access, Actor, InstanceRole, Principal, ProjectId, ProjectRole, UserId, resolve_webhook_token,
};

async fn project(ctx: &Ctx, id: &str, prefix: &str, repo: Option<&str>) {
    sqlx::query(
        "INSERT INTO projects (id, prefix, name, repo, created_at) VALUES (?, ?, ?, ?, '2026-01-01T00:00:00.000Z')",
    )
    .bind(id)
    .bind(prefix)
    .bind(id)
    .bind(repo)
    .execute(ctx.db.pool())
    .await
    .unwrap();
}

fn as_access(ctx: &Ctx, access: Access) -> Ctx {
    Ctx::new(
        ctx.db.clone(),
        ctx.events.clone(),
        ctx.config.clone(),
        access,
        RequestMeta::fixture(),
    )
}

fn user_access(name: &str, grants: &[(&str, ProjectRole)]) -> Access {
    Access::user(Principal::new(
        Actor::new(UserId::generate().unwrap(), name),
        InstanceRole::Member,
        grants
            .iter()
            .map(|(project, role)| (ProjectId::new(*project), *role)),
    ))
}

async fn create_token(ctx: &Ctx, project_id: &str, name: &str) -> Value {
    dispatch(
        ctx,
        "webhook_tokens_create",
        json!({"project_id": project_id, "name": name}),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn writer_creates_lists_and_revokes_tokens_for_a_granted_project() {
    let local = context().await;
    project(&local, "p1", "ONE", Some("github.com/acme/one")).await;
    let writer = as_access(&local, user_access("alice", &[("p1", ProjectRole::Write)]));

    let first = create_token(&writer, "p1", "ci").await;
    let first_token = first["token"].as_str().unwrap().to_owned();
    let first_id = first["id"].as_str().unwrap().to_owned();
    assert!(first_token.starts_with("xbl_hook_"));
    assert!(first["revoked_at"].is_null());

    let second = create_token(&writer, "p1", "ci-next").await;
    assert_ne!(second["token"], first["token"]);
    let duplicate = dispatch(
        &writer,
        "webhook_tokens_create",
        json!({"project_id": "p1", "name": "ci"}),
    )
    .await
    .unwrap_err();
    assert_eq!(duplicate.kind(), AppErrorKind::Conflict);

    let listed = dispatch(&writer, "webhook_tokens_list", json!({"project_id": "p1"}))
        .await
        .unwrap();
    assert_eq!(listed["items"].as_array().unwrap().len(), 2);
    assert!(!listed.to_string().contains(&first_token));
    assert!(listed["items"][0].get("token").is_none());

    let revoked = dispatch(
        &writer,
        "webhook_tokens_revoke",
        json!({"token_id": first_id}),
    )
    .await
    .unwrap();
    assert!(revoked["revoked_at"].is_string());
    assert!(
        resolve_webhook_token(&local.db, &first_token)
            .await
            .unwrap()
            .is_none()
    );
    let active = resolve_webhook_token(&local.db, second["token"].as_str().unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(active.name, "ci-next");

    let listed = dispatch(&writer, "webhook_tokens_list", json!({"project_id": "p1"}))
        .await
        .unwrap();
    assert_eq!(listed["items"].as_array().unwrap().len(), 2);
    let revoked_items: Vec<&Value> = listed["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["revoked_at"].is_string())
        .collect();
    assert_eq!(revoked_items.len(), 1);

    let activity: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM activity WHERE op IN ('webhook_tokens_create', 'webhook_tokens_revoke')",
    )
    .fetch_one(local.db.pool())
    .await
    .unwrap();
    assert_eq!(activity, 0);
}

#[tokio::test]
async fn permissions_hide_ungranted_projects_and_block_read_only_writes() {
    let local = context().await;
    project(&local, "p1", "ONE", Some("github.com/acme/one")).await;
    let created = create_token(&local, "p1", "ci").await;
    let token_id = created["id"].as_str().unwrap().to_owned();

    let reader = as_access(&local, user_access("bob", &[("p1", ProjectRole::Read)]));
    let listed = dispatch(&reader, "webhook_tokens_list", json!({"project_id": "p1"}))
        .await
        .unwrap();
    assert_eq!(listed["items"].as_array().unwrap().len(), 1);

    let error = dispatch(
        &reader,
        "webhook_tokens_create",
        json!({"project_id": "p1", "name": "ci-bob"}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Forbidden);

    let error = dispatch(
        &reader,
        "webhook_tokens_revoke",
        json!({"token_id": token_id}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Forbidden);

    let outsider = as_access(&local, user_access("carol", &[]));
    for (tool, input) in [
        ("webhook_tokens_list", json!({"project_id": "p1"})),
        (
            "webhook_tokens_create",
            json!({"project_id": "p1", "name": "ci-carol"}),
        ),
        ("webhook_tokens_revoke", json!({"token_id": token_id})),
        ("webhook_tokens_list", json!({"project_id": "missing"})),
    ] {
        let error = dispatch(&outsider, tool, input).await.unwrap_err();
        assert_eq!(error.kind(), AppErrorKind::NotFound, "{tool}: {error}");
    }

    let error = dispatch(
        &local,
        "webhook_tokens_create",
        json!({"project_id": "  ", "name": "ci"}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Validation);
    assert_eq!(error.message(), "project_id must not be empty");
}

#[tokio::test]
async fn creating_a_token_requires_a_repository_and_has_no_idempotency_replay() {
    let local = context().await;
    project(&local, "p2", "TWO", None).await;
    let error = dispatch(
        &local,
        "webhook_tokens_create",
        json!({"project_id": "p2", "name": "ci"}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Validation);
    assert!(error.message().contains("projects_update"), "{error}");

    project(&local, "p1", "ONE", Some("github.com/acme/one")).await;
    let first = create_token(&local, "p1", "ci").await;
    let error = dispatch(
        &local,
        "webhook_tokens_create",
        json!({"project_id": "p1", "name": "ci"}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Conflict);
    let receipts: i64 = sqlx::query_scalar("SELECT count(*) FROM idempotency_receipt")
        .fetch_one(local.db.pool())
        .await
        .unwrap();
    assert_eq!(receipts, 0);
    let _ = first;
}

#[tokio::test]
async fn webhook_access_is_rejected_outside_the_hook() {
    let local = context().await;
    project(&local, "p1", "HOK", Some("github.com/acme/hooks")).await;
    project(&local, "p2", "FOR", Some("github.com/acme/foreign")).await;
    let first = dispatch(
        &local,
        "tasks_create",
        json!({"project_id": "p1", "title": "First", "status": "open"}),
    )
    .await
    .unwrap();
    let second = dispatch(
        &local,
        "tasks_create",
        json!({"project_id": "p1", "title": "Second", "status": "open"}),
    )
    .await
    .unwrap();
    let foreign = dispatch(
        &local,
        "tasks_create",
        json!({"project_id": "p2", "title": "Foreign", "status": "open"}),
    )
    .await
    .unwrap();
    let created = create_token(&local, "p1", "ci").await;
    let record = resolve_webhook_token(&local.db, created["token"].as_str().unwrap())
        .await
        .unwrap()
        .unwrap();
    let webhook = as_access(
        &local,
        Access::webhook(record.project_id.clone(), record.id.clone()),
    );

    let error = dispatch(&webhook, "projects_list", json!({}))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Forbidden);
    let error = dispatch(
        &webhook,
        "tasks_create",
        json!({"project_id": "p1", "title": "Denied"}),
    )
    .await
    .unwrap_err();
    assert!(error.kind() == AppErrorKind::NotFound || error.kind() == AppErrorKind::Forbidden);
    let error = dispatch(&webhook, "webhook_tokens_list", json!({"project_id": "p1"}))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Forbidden);
    let error = dispatch(
        &webhook,
        "webhook_tokens_create",
        json!({"project_id": "p1", "name": "other"}),
    )
    .await
    .unwrap_err();
    assert!(error.kind() == AppErrorKind::NotFound || error.kind() == AppErrorKind::Forbidden);
    let error = dispatch(
        &webhook,
        "webhook_tokens_revoke",
        json!({"token_id": record.id.as_str()}),
    )
    .await
    .unwrap_err();
    assert!(error.kind() == AppErrorKind::NotFound || error.kind() == AppErrorKind::Forbidden);
    let error = dispatch(
        &webhook,
        "xboct_log_batch",
        json!({"calls": [{"tool": "projects_list", "args": {}}]}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Forbidden);

    let remote = "github.com/acme/hooks";
    let error = dispatch(
        &webhook,
        "hook",
        json!({"remote": "github.com/acme/other", "tasks": [first["number"]], "reason": "fixed"}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Forbidden);
    assert_eq!(
        error.message(),
        "the remote does not match the project repository"
    );

    let error = dispatch(
        &webhook,
        "hook",
        json!({"remote": "github.com/acme", "tasks": [first["number"]], "reason": "fixed"}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Validation);

    let error = dispatch(
        &webhook,
        "hook",
        json!({"remote": remote, "tasks": [foreign["id"]], "reason": "fixed"}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Validation);
    assert!(error.message().contains("does not belong to project HOK"));

    let error = dispatch(
        &local,
        "hook",
        json!({"remote": remote, "tasks": [first["number"]], "reason": "fixed"}),
    )
    .await
    .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Unauthorized);

    let result = dispatch(
        &webhook,
        "hook",
        json!({
            "remote": "https://GitHub.com/Acme/Hooks.git",
            "tasks": [first["number"], second["id"], 999999],
            "reason": "fixed"
        }),
    )
    .await
    .unwrap();
    assert_eq!(result["succeeded"], 2);
    assert_eq!(result["failed"], 1);

    let closed = dispatch(&local, "tasks_get", json!({"task_id": first["id"]}))
        .await
        .unwrap();
    assert_eq!(closed["status"], "done");
    let untouched = dispatch(&local, "tasks_get", json!({"task_id": foreign["id"]}))
        .await
        .unwrap();
    assert_eq!(untouched["status"], "open");
}
