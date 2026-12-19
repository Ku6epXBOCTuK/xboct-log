use std::path::Path;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use serde_json::{Value, json};
use tower::ServiceExt;
use xboct_log_core::{Config, DataDir, Db, Events};
use xboct_log_server::{AppState, SqliteSessionStore, WebDir, app};

const LEGACY_VERSION: &str = "2025-06-18";

#[tokio::test]
async fn an_old_session_id_works_after_a_restart() {
    let dir = xboct_log_test_support::scratch_dir("mcp-sessions");
    let first = router(&dir).await;
    let (status, session) = rpc(&first, "initialize", initialize_params(), None).await;
    assert_eq!(status, StatusCode::OK);
    let session = session.expect("initialize answers with a session id");

    drop(first);
    let second = router(&dir).await;
    let (status, _) = rpc(&second, "tools/list", json!({}), Some(&session)).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_deleted_session_stays_gone_after_a_restart() {
    let dir = xboct_log_test_support::scratch_dir("mcp-sessions");
    let first = router(&dir).await;
    let (_, session) = rpc(&first, "initialize", initialize_params(), None).await;
    let session = session.expect("initialize answers with a session id");
    let response = first
        .clone()
        .oneshot(
            Request::delete("/mcp")
                .header(header::HOST, "localhost")
                .header("mcp-session-id", &session)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);

    drop(first);
    let second = router(&dir).await;
    let (status, _) = rpc(&second, "tools/list", json!({}), Some(&session)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn sessions_expire_after_the_retention_window() {
    let dir = xboct_log_test_support::scratch_dir("mcp-sessions-expiry");
    let first = router(&dir).await;
    let (_, session) = rpc(&first, "initialize", initialize_params(), None).await;
    let session = session.expect("initialize answers with a session id");

    let db = Db::open(dir.join("mcp-sessions.db")).await.unwrap();
    sqlx::query("UPDATE sessions SET saved_at = 0 WHERE session_id = ?")
        .bind(&session)
        .execute(db.pool())
        .await
        .unwrap();
    db.close().await;
    drop(first);

    let second = router(&dir).await;
    let (status, _) = rpc(&second, "tools/list", json!({}), Some(&session)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn two_stores_keep_both_sessions() {
    let dir = xboct_log_test_support::scratch_dir("mcp-sessions-parallel");
    let first = router(&dir).await;
    let second = router(&dir).await;

    let (_, one) = rpc(&first, "initialize", initialize_params(), None).await;
    let (_, two) = rpc(&second, "initialize", initialize_params(), None).await;
    let one = one.expect("first session id");
    let two = two.expect("second session id");
    assert_ne!(one, two);

    drop(first);
    drop(second);

    let third = router(&dir).await;
    for session in [&one, &two] {
        let (status, _) = rpc(&third, "tools/list", json!({}), Some(session)).await;
        assert_eq!(status, StatusCode::OK, "session {session} was lost");
    }
}

fn initialize_params() -> Value {
    json!({
        "protocolVersion": LEGACY_VERSION,
        "capabilities": {},
        "clientInfo": { "name": "sessions-test", "version": "0.0.0" },
    })
}

async fn router(dir: &Path) -> Router {
    let config = Arc::new(
        Config::from_lookup(DataDir::new(dir).unwrap(), |name| {
            (name == "XBOCT_LOG_BACKUP_DISABLED").then(|| "1".to_owned())
        })
        .unwrap(),
    );
    let db = Arc::new(Db::open(config.data.db()).await.unwrap());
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
    app(
        AppState {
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
        },
        true,
    )
}

async fn rpc(
    router: &Router,
    method: &str,
    params: Value,
    session: Option<&str>,
) -> (StatusCode, Option<String>) {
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
    let _ = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, session)
}
