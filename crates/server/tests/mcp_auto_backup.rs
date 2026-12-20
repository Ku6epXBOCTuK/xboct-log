use std::path::Path;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tower::ServiceExt;
use xboct_log_core::{Config, DataDir, Db, Events};
use xboct_log_server::{AppState, SqliteSessionStore, WebDir, app};

const LEGACY_VERSION: &str = "2025-06-18";

async fn router(dir: &Path) -> (Router, AppState) {
    let config = Arc::new(Config::from_lookup(DataDir::new(dir).unwrap(), |_| None).unwrap());
    let db = Arc::new(Db::open(config.data.db()).await.unwrap());
    db.migrate().await.unwrap();
    let sessions = Arc::new(
        SqliteSessionStore::open(config.data.sessions_db())
            .await
            .unwrap(),
    );
    let runtime = xboct_log_server::auth::AuthRuntime::open(
        &config,
        Arc::new(xboct_log_server::accounts::DatabaseProjects::new(
            db.clone(),
        )),
    )
    .await
    .unwrap();
    let auth = runtime.auth();
    let accounts = runtime.accounts();
    xboct_log_test_support::write_web(&dir.join("web"));
    let web = Arc::new(WebDir::open(dir.join("web")).unwrap());
    let state = AppState {
        db,
        config,
        events: Arc::new(Events::new()),
        sessions,
        auth,
        accounts,
        oauth: xboct_log_server::oauth::OAuthRuntime::production(
            xboct_log_server::oauth::PublicOrigin::parse("http://127.0.0.1:45883").unwrap(),
        ),
        web,
        instance_id: "test-instance".to_owned(),
    };
    let router = app(state.clone(), true);
    (router, state)
}

async fn rpc(
    router: &Router,
    method: &str,
    params: Value,
    session: Option<&str>,
) -> (StatusCode, Option<String>, String) {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let mut request = Request::post("/mcp")
        .header(header::HOST, "localhost")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, "application/json, text/event-stream");
    if let Some(session) = session {
        request = request.header("mcp-session-id", session);
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let session = response
        .headers()
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, session, String::from_utf8(body.to_vec()).unwrap())
}

fn messages(body: &str) -> Vec<Value> {
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        return vec![value];
    }
    body.lines()
        .filter_map(|line| line.strip_prefix("data:").map(str::trim))
        .filter(|data| !data.is_empty())
        .filter_map(|data| serde_json::from_str::<Value>(data).ok())
        .collect()
}

async fn initialize(router: &Router) -> String {
    let (status, session, _) = rpc(
        router,
        "initialize",
        json!({
            "protocolVersion": LEGACY_VERSION,
            "capabilities": {},
            "clientInfo": { "name": "auto-backup-test", "version": "0.0.0" },
        }),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    session.expect("initialize answers with a session id")
}

async fn call_tool(router: &Router, session: &str, name: &str, arguments: Value) -> Value {
    let (status, _, body) = rpc(
        router,
        "tools/call",
        json!({ "name": name, "arguments": arguments }),
        Some(session),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    messages(&body)
        .into_iter()
        .find_map(|message| message.get("result").cloned())
        .expect("tools/call returns a result")
}

#[tokio::test]
async fn a_failed_auto_backup_rejects_the_command_before_any_change() {
    let dir = xboct_log_test_support::scratch_dir("mcp-auto-backup-fail");
    let backup = dir.join("backups");
    std::fs::write(&backup, b"not a directory").unwrap();
    let (router, state) = router(&dir).await;
    let mut events = state.events.subscribe();
    let session = initialize(&router).await;

    let result = call_tool(&router, &session, "tags_create", json!({"name": "active"})).await;

    assert_eq!(result.get("isError"), Some(&json!(true)), "{result}");
    assert!(!result.to_string().contains(&dir.display().to_string()));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM tags WHERE name = 'active'")
        .fetch_one(state.db.pool())
        .await
        .unwrap();
    assert_eq!(count, 0);
    assert!(events.try_recv().is_err());
    let status: String = sqlx::query_scalar(
        "SELECT status FROM request_log WHERE op = 'tags_create' AND source = 'mcp'",
    )
    .fetch_one(state.db.pool())
    .await
    .unwrap();
    assert_eq!(status, "error");

    drop(router);
    drop(state);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn accepts_an_attachment_body_above_the_default_mcp_limit() {
    let dir = xboct_log_test_support::scratch_dir("mcp-large-body");
    let (router, state) = router(&dir).await;
    xboct_log_core::ensure_inbox(&*state.db).await.unwrap();
    let session = initialize(&router).await;
    let encoded = STANDARD.encode(vec![b'a'; 3 * 1024 * 1024]);

    let result = call_tool(
        &router,
        &session,
        "tasks_create",
        json!({
            "project_id": "inbox",
            "title": "Large MCP attachment",
            "attachments": [{"filename": "big.txt", "content_base64": encoded}]
        }),
    )
    .await;

    assert_ne!(result.get("isError"), Some(&json!(true)), "{result}");
    drop(router);
    drop(state);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn an_mcp_command_snapshots_the_state_before_the_change() {
    let dir = xboct_log_test_support::scratch_dir("mcp-auto-backup");
    let backup = dir.join("backups");
    let (router, state) = router(&dir).await;
    let session = initialize(&router).await;

    let result = call_tool(&router, &session, "tags_create", json!({"name": "active"})).await;

    assert_ne!(result.get("isError"), Some(&json!(true)), "{result}");
    let live: i64 = sqlx::query_scalar("SELECT count(*) FROM tags WHERE name = 'active'")
        .fetch_one(state.db.pool())
        .await
        .unwrap();
    assert_eq!(live, 1);
    let snapshots: Vec<_> = std::fs::read_dir(backup.join("auto"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "db"))
        .collect();
    assert_eq!(snapshots.len(), 1);
    let snapshot = Db::open(&snapshots[0]).await.unwrap();
    let saved: i64 = sqlx::query_scalar("SELECT count(*) FROM tags WHERE name = 'active'")
        .fetch_one(snapshot.pool())
        .await
        .unwrap();
    assert_eq!(saved, 0);
    snapshot.close().await;

    drop(router);
    drop(state);
    let _ = std::fs::remove_dir_all(dir);
}
