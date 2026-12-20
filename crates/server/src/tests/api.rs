use super::*;
use crate::accounts::test_authority;
use crate::auth::{Password, Username};
use crate::routes::{SESSION_EXPIRED_BODY, normalize_mcp_response};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use xboct_log_core::AppError;
use xboct_log_core::{CommonError, InstanceRole, VersionedEntity};

async fn json_post(
    app: &TestApp,
    uri: &str,
    body: Value,
    client: Option<&str>,
) -> (StatusCode, Value) {
    json_post_with_headers(app, uri, body, client, &[]).await
}

async fn json_post_with_headers(
    app: &TestApp,
    uri: &str,
    body: Value,
    client: Option<&str>,
    headers: &[(&str, &str)],
) -> (StatusCode, Value) {
    let (status, _, bytes) = app
        .post_json_with_headers(uri, &body.to_string(), client, headers)
        .await;
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn create_hook_token(app: &TestApp, project_id: &str, name: &str) -> String {
    let (status, created) = json_post(
        app,
        "/api/webhook_tokens_create",
        serde_json::json!({"project_id": project_id, "name": name}),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    created["token"].as_str().unwrap().to_owned()
}

async fn hook_post(
    app: &TestApp,
    token: &str,
    body: Value,
    client: Option<&str>,
) -> (StatusCode, Value) {
    let authorization = format!("Bearer {token}");
    json_post_with_headers(
        app,
        "/api/hook",
        body,
        client,
        &[("Authorization", authorization.as_str())],
    )
    .await
}

#[tokio::test]
async fn passes_the_operation_result_through_unchanged() {
    let response = ok_response(serde_json::json!([{"id": "a"}]));
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(value, serde_json::json!([{"id": "a"}]));

    let response = ok_response(serde_json::json!({"items": []}));
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(value, serde_json::json!({"items": []}));
}

#[tokio::test]
async fn health_reports_the_app_and_the_instance_id() {
    let app = test_app().await;
    let (status, headers, body) = app.get("/api/health").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "application/json");
    assert_eq!(header(&headers, "cache-control"), "no-store");

    let value: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(value["ok"], true);
    assert_eq!(value["app"], "xboct-log");
    assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(value["instanceId"], TEST_INSTANCE_ID);
    assert!(value.get("data").is_none());

    app.stop().await;
}

#[tokio::test]
async fn backup_create_returns_details_without_the_server_path() {
    let app = test_app().await;
    sqlx::query("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL)")
        .execute(app.state.db.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO notes (body) VALUES ('kept')")
        .execute(app.state.db.pool())
        .await
        .unwrap();

    let (status, headers, body) = app.post("/api/backup_create").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "application/json");

    let value: Value = serde_json::from_slice(&body).unwrap();
    assert!(value.get("path").is_none());
    assert_eq!(value["kind"], "manual");
    let name = value["name"].as_str().unwrap();
    assert!(name.ends_with(".db"));
    assert!(value["size"].as_u64().unwrap() > 0);
    assert!(value["mtime"].is_string());
    let path = app.state.config.data.backups().join("manual").join(name);
    assert!(path.exists());

    let snapshot = Db::open(&path).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM notes")
        .fetch_one(snapshot.pool())
        .await
        .unwrap();
    assert_eq!(count, 1);
    snapshot.close().await;

    let (status, _, _) = app.post("/api/backup_create").await;
    assert_eq!(status, StatusCode::OK);

    app.stop().await;
}

#[tokio::test]
async fn serves_every_operation_over_rest() {
    let app = test_migrated_app().await;

    let (status, _, body) = app.post_json("/api/tags_dictionary", "", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, br#"{"items":[]}"#);

    let (status, _, body) = app
        .post_json("/api/tags_create", r#"{"name":"api"}"#, Some("tab-7"))
        .await;
    assert_eq!(status, StatusCode::OK);
    let created: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(created["name"], "api");
    assert_eq!(created["archived"], false);

    let (_, _, body) = app.post_json("/api/tags_dictionary", "", None).await;
    assert_eq!(body, br#"{"items":["api"]}"#);

    let (status, _, _) = app
        .post_json(
            "/api/tags_update",
            r#"{"name":"api","patch":{"archived":true}}"#,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = app.post_json("/api/tags_dictionary", "", None).await;
    assert_eq!(body, br#"{"items":[]}"#);

    app.stop().await;
}

#[tokio::test]
async fn reports_operation_errors_as_json() {
    let app = test_app().await;

    let (status, headers, body) = app
        .post_json(
            "/api/tags_rename",
            r#"{"name":"nope","new_name":"x"}"#,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(header(&headers, "content-type"), "application/json");
    let error: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(error["kind"], "not_found");
    assert_eq!(error["message"], "tag nope not found");

    let (status, _, body) = app.post_json("/api/tasks_list", "not json", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let error: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(error["kind"], "validation");

    app.stop().await;
}

#[tokio::test]
async fn reports_a_stale_conflict_reason_as_json() {
    let response = error_response(&AppError::from(CommonError::StaleVersion {
        entity: VersionedEntity::plan_note("1"),
        expected: "before".to_string(),
    }));
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let error: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(error["kind"], "conflict");
    assert_eq!(error["reason"], "stale_version");
    assert_eq!(error["message"], "plan note 1 changed since before");
}

#[tokio::test]
async fn maps_a_terminated_session_error_to_not_found() {
    for body in [
        "Encounter an error when restore session: Session error: Session service terminated",
        "Encounter an error when get session: Session error: Session service terminated",
    ] {
        let response = Response::builder()
            .status(StatusCode::INTERNAL_SERVER_ERROR)
            .body(Body::from(body))
            .unwrap();
        let response = normalize_mcp_response(response).await;

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(bytes, SESSION_EXPIRED_BODY);
    }
}

#[tokio::test]
async fn keeps_other_internal_errors_unchanged() {
    let response = Response::builder()
        .status(StatusCode::INTERNAL_SERVER_ERROR)
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from("boom"))
        .unwrap();
    let response = normalize_mcp_response(response).await;

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(header(response.headers(), "content-type"), "text/plain");
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&bytes[..], b"boom");
}

#[tokio::test]
async fn normalizes_repository_keys_for_project_matching() {
    let app = test_migrated_app().await;
    let (status, project) = json_post(
        &app,
        "/api/projects_create",
        serde_json::json!({
            "name": "Mixed",
            "prefix": "MIX",
            "repo": "https://GitHub.com/Acme/Hooks.git"
        }),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{project}");
    assert_eq!(project["repo"], "github.com/acme/hooks");

    let (status, listed) = json_post(
        &app,
        "/api/projects_list",
        serde_json::json!({"repo": "github.com/ACME/Hooks/"}),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["items"].as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed["items"][0]["id"], project["id"]);

    let (status, error) = json_post(
        &app,
        "/api/projects_list",
        serde_json::json!({"repo": "github.com/acme"}),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["kind"], "validation");
    app.stop().await;
}

#[tokio::test]
async fn repo_keys_normalizes_values_and_returns_null_for_invalid_ones() {
    let app = test_app().await;
    let (status, result) = json_post(
        &app,
        "/api/repo_keys",
        serde_json::json!({
            "values": [
                "https://GitHub.com/Acme/Hooks.git",
                "github.com/owner",
                "git@github.com:ACME/Hooks.git"
            ]
        }),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert_eq!(
        result["keys"],
        serde_json::json!(["github.com/acme/hooks", null, "github.com/acme/hooks"])
    );
    app.stop().await;
}

#[tokio::test]
async fn closes_hook_tasks_and_records_the_caller() {
    let app = test_migrated_app().await;
    let (status, project) = json_post(
        &app,
        "/api/projects_create",
        serde_json::json!({
            "name": "Hook",
            "prefix": "HOK",
            "repo": "github.com/acme/hooks"
        }),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let project_id = project["id"].as_str().unwrap();
    let token = create_hook_token(&app, project_id, "post-commit").await;
    assert!(token.starts_with("xbl_hook_"), "{token}");

    let mut tasks = Vec::new();
    for title in ["First", "Second"] {
        let (status, task) = json_post(
            &app,
            "/api/tasks_create",
            serde_json::json!({"project_id": project_id, "title": title}),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        tasks.push(task);
    }

    let (status, result) = hook_post(
        &app,
        &token,
        serde_json::json!({
            "remote": "git@github.com:acme/hooks.git",
            "tasks": [tasks[0]["number"], tasks[1]["id"]],
            "reason": "fixed"
        }),
        Some("git-hook"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert_eq!(result["succeeded"], 2);
    assert_eq!(result["failed"], 0);

    for task in &tasks {
        let (status, closed) = json_post(
            &app,
            "/api/tasks_get",
            serde_json::json!({"task_id": task["id"]}),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(closed["status"], "done");
    }

    let clients: Vec<String> =
        sqlx::query_scalar("SELECT client FROM activity WHERE op = 'hook' ORDER BY id")
            .fetch_all(app.state.db.pool())
            .await
            .unwrap();
    assert_eq!(clients, vec!["git-hook".to_owned(), "git-hook".to_owned()]);
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM webhook_tokens")
        .fetch_one(app.state.db.pool())
        .await
        .unwrap();
    assert_eq!(stored.len(), 64);
    assert_ne!(stored, token);
    let (status, listed) = json_post(
        &app,
        "/api/webhook_tokens_list",
        serde_json::json!({"project_id": project_id}),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!listed.to_string().contains(&token));
    assert!(!listed.to_string().contains(&stored));

    app.stop().await;
}

#[tokio::test]
async fn rejects_hook_payloads_before_any_write() {
    let app = test_migrated_app().await;
    let (_, project) = json_post(
        &app,
        "/api/projects_create",
        serde_json::json!({
            "name": "Hook",
            "prefix": "HOK",
            "repo": "github.com/acme/hooks"
        }),
        None,
    )
    .await;
    let project_id = project["id"].as_str().unwrap();
    let (_, foreign) = json_post(
        &app,
        "/api/projects_create",
        serde_json::json!({"name": "Foreign", "prefix": "FRN"}),
        None,
    )
    .await;
    let (_, task) = json_post(
        &app,
        "/api/tasks_create",
        serde_json::json!({"project_id": project_id, "title": "Hook task"}),
        None,
    )
    .await;
    let (_, foreign_task) = json_post(
        &app,
        "/api/tasks_create",
        serde_json::json!({"project_id": foreign["id"], "title": "Foreign task"}),
        None,
    )
    .await;
    let token = create_hook_token(&app, project_id, "ci").await;

    let (status, error) = hook_post(
        &app,
        &token,
        serde_json::json!({
            "remote": "github.com/acme",
            "tasks": [task["number"]],
            "reason": "fixed"
        }),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(error["kind"], "validation");

    let (status, error) = hook_post(
        &app,
        &token,
        serde_json::json!({
            "remote": "github.com/acme/unknown",
            "tasks": [task["number"]],
            "reason": "fixed"
        }),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(error["kind"], "forbidden");
    assert_eq!(
        error["message"],
        "the remote does not match the project repository"
    );

    let (status, error) = hook_post(
        &app,
        &token,
        serde_json::json!({
            "remote": "github.com/acme/hooks",
            "tasks": [foreign_task["id"]],
            "reason": "fixed"
        }),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        error["message"],
        format!(
            "task {} does not belong to project HOK",
            foreign_task["id"].as_str().unwrap()
        )
    );

    let authorization = format!("Bearer {token}");
    let (status, _, _) = app
        .post_json_with_headers(
            "/api/hook",
            "not json",
            None,
            &[("Authorization", authorization.as_str())],
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, result) = hook_post(
        &app,
        &token,
        serde_json::json!({
            "remote": "github.com/acme/hooks",
            "tasks": [task["number"], 999999],
            "reason": "fixed"
        }),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(result["succeeded"], 1);
    assert_eq!(result["failed"], 1);
    assert_eq!(result["items"][1]["error"]["kind"], "not_found");

    let (status, current) = json_post(
        &app,
        "/api/tasks_get",
        serde_json::json!({"task_id": foreign_task["id"]}),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(current["status"], "backlog");

    let (_, no_repo) = json_post(
        &app,
        "/api/projects_create",
        serde_json::json!({"name": "No repo", "prefix": "NOR"}),
        None,
    )
    .await;
    let (status, error) = json_post(
        &app,
        "/api/webhook_tokens_create",
        serde_json::json!({"project_id": no_repo["id"], "name": "ci"}),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("projects_update"),
        "{error}"
    );

    app.stop().await;
}

#[tokio::test]
async fn hook_requires_an_active_project_token() {
    let app = test_migrated_app().await;
    let (_, project) = json_post(
        &app,
        "/api/projects_create",
        serde_json::json!({
            "name": "Hook",
            "prefix": "HOK",
            "repo": "github.com/acme/hooks"
        }),
        None,
    )
    .await;
    let project_id = project["id"].as_str().unwrap();
    let (_, task) = json_post(
        &app,
        "/api/tasks_create",
        serde_json::json!({"project_id": project_id, "title": "Hook task"}),
        None,
    )
    .await;
    let payload = serde_json::json!({
        "remote": "github.com/acme/hooks",
        "tasks": [task["number"]],
        "reason": "fixed"
    });
    let token = create_hook_token(&app, project_id, "ci").await;

    let (status, error) = json_post(&app, "/api/hook", payload.clone(), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error["message"], "a valid hook token is required");

    let invalid = "xbl_hook_invalid";
    let (status, error) = hook_post(&app, invalid, payload.clone(), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error["message"], "a valid hook token is required");
    assert!(!error.to_string().contains(invalid));

    let (status, error) = json_post_with_headers(
        &app,
        "/api/hook",
        payload.clone(),
        None,
        &[("x-xboct-token", token.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error["message"], "a valid hook token is required");

    let cookie = format!("xboct_session={token}");
    let (status, error) = json_post_with_headers(
        &app,
        "/api/hook",
        payload.clone(),
        None,
        &[("Cookie", cookie.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error["message"], "a valid hook token is required");

    let (_, listed) = json_post(
        &app,
        "/api/webhook_tokens_list",
        serde_json::json!({"project_id": project_id}),
        None,
    )
    .await;
    let token_id = listed["items"][0]["id"].as_str().unwrap().to_owned();
    let (status, revoked) = json_post(
        &app,
        "/api/webhook_tokens_revoke",
        serde_json::json!({"token_id": token_id}),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(revoked["revoked_at"].is_string());

    let (status, error) = hook_post(&app, &token, payload, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error["message"], "a valid hook token is required");
    assert!(!error.to_string().contains(&token));

    app.stop().await;
}

#[tokio::test]
async fn hook_rejects_user_credentials_but_accepts_a_project_token() {
    let app = test_migrated_app().await;
    let (_, project) = json_post(
        &app,
        "/api/projects_create",
        serde_json::json!({
            "name": "Hook",
            "prefix": "HOK",
            "repo": "github.com/acme/hooks"
        }),
        None,
    )
    .await;
    let project_id = project["id"].as_str().unwrap();
    let (_, task) = json_post(
        &app,
        "/api/tasks_create",
        serde_json::json!({"project_id": project_id, "title": "Hook task"}),
        None,
    )
    .await;
    let token = create_hook_token(&app, project_id, "ci").await;

    let username = Username::parse("alice").unwrap();
    app.state
        .accounts
        .create_user(
            &test_authority(),
            &username,
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    let machine = app
        .state
        .accounts
        .create_user_token(&test_authority(), &username, "agent")
        .await
        .unwrap();
    let payload = serde_json::json!({
        "remote": "github.com/acme/hooks",
        "tasks": [task["number"]],
        "reason": "fixed"
    });

    let bearer = format!("Bearer {}", machine.token.expose());
    let (status, error) = json_post_with_headers(
        &app,
        "/api/hook",
        payload.clone(),
        None,
        &[("Authorization", bearer.as_str())],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error["message"], "a valid hook token is required");

    let (status, error) = json_post_with_headers(
        &app,
        "/api/hook",
        payload.clone(),
        None,
        &[("x-xboct-token", machine.token.expose())],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error["message"], "a valid hook token is required");

    let (status, result) = hook_post(&app, &token, payload, Some("git-hook")).await;
    assert_eq!(status, StatusCode::OK, "{result}");
    assert_eq!(result["succeeded"], 1);

    app.stop().await;
}

#[tokio::test]
async fn accepts_an_attachment_body_above_the_default_limit() {
    let app = test_migrated_app().await;
    let (status, _, body) = app
        .post_json(
            "/api/projects_create",
            r#"{"name":"Alpha","prefix":"ALP"}"#,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let project: Value = serde_json::from_slice(&body).unwrap();

    let encoded = STANDARD.encode(vec![b'a'; 3 * 1024 * 1024]);
    let request = serde_json::json!({
        "project_id": project["id"],
        "title": "Large attachment",
        "attachments": [{"filename": "big.txt", "content_base64": encoded}]
    });
    let (status, _, body) = app
        .post_json("/api/tasks_create", &request.to_string(), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));

    app.stop().await;
}

#[tokio::test]
async fn disables_the_hook_on_a_non_loopback_address() {
    let app = test_app().await;
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/hook")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .unwrap();
    let response = crate::app(app.state.clone(), false)
        .oneshot(request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let error: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("disabled on a non-loopback address")
    );

    app.stop().await;
}
