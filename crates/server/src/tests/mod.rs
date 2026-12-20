use std::{net::SocketAddr, path::PathBuf};

use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use axum::{
    body::{Body, to_bytes},
    extract::ConnectInfo,
};
use serde_json::Value;
use tower::ServiceExt;
use xboct_log_core::{BackupConfig, DataDir};

use super::*;
use crate::auth::AuthRuntime;

pub const TEST_INSTANCE_ID: &str = "019b5f6a-7c8d-7e12-8abc-9def01234567";
pub const PEER: &str = "127.0.0.1:41000";

struct TestApp {
    dir: PathBuf,
    state: AppState,
    router: Router,
}

async fn test_app() -> TestApp {
    test_app_with_events(Events::new()).await
}

async fn test_app_with_events(events: Events) -> TestApp {
    test_app_with(events, false).await
}

async fn test_migrated_app() -> TestApp {
    test_app_with(Events::new(), true).await
}

async fn test_app_with(events: Events, migrated: bool) -> TestApp {
    let dir = xboct_log_test_support::scratch_dir("server");

    let db = Db::open(":memory:").await.unwrap();
    if migrated {
        db.migrate().await.unwrap();
    } else {
        sqlx::query("CREATE TABLE tasks (id TEXT PRIMARY KEY, key TEXT NOT NULL)")
            .execute(db.pool())
            .await
            .unwrap();
        sqlx::query(
            "CREATE TABLE tags (
                name TEXT PRIMARY KEY,
                archived INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            )",
        )
        .execute(db.pool())
        .await
        .unwrap();
        sqlx::query(
            "CREATE TABLE task_attachments (
                id TEXT PRIMARY KEY,
                task_id TEXT NOT NULL,
                file_name TEXT NOT NULL,
                stored_name TEXT NOT NULL,
                deleted_at TEXT
            )",
        )
        .execute(db.pool())
        .await
        .unwrap();
        sqlx::query("INSERT INTO tasks (id, key) VALUES ('t1', 'SPA-1')")
            .execute(db.pool())
            .await
            .unwrap();
    }

    let config = Config {
        data: DataDir::new(dir.join("data")).unwrap(),
        backup: BackupConfig {
            time: chrono::NaiveTime::from_hms_opt(3, 0, 0).unwrap(),
            weekday: chrono::Weekday::Sun,
            daily_keep: Some(7),
            weekly_keep: Some(4),
            auto_keep: Some(48),
            auto_interval_min: std::num::NonZeroU32::new(30).unwrap(),
            disabled: false,
        },
        activity_keep_days: 365,
        request_log_keep_days: 30,
        idempotency_window_secs: 300,
        session_ttl_secs: 604_800,
        login_max_per_source: 100,
        login_max_per_user: 10,
        login_window_secs: 900,
        password_min_length: 12,
        public_url: None,
    };
    let db = Arc::new(db);
    let runtime = AuthRuntime::open(
        &config,
        Arc::new(crate::accounts::DatabaseProjects::new(db.clone())),
    )
    .await
    .unwrap();
    let auth = runtime.auth();
    let accounts = runtime.accounts();
    xboct_log_test_support::write_web(&dir.join("web"));
    let web = Arc::new(WebDir::open(dir.join("web")).unwrap());
    let state = AppState {
        db,
        config: Arc::new(config),
        events: Arc::new(events),
        sessions: Arc::new(SqliteSessionStore::open(":memory:").await.unwrap()),
        auth,
        accounts,
        oauth: crate::oauth::OAuthRuntime::production(
            crate::oauth::PublicOrigin::parse("http://127.0.0.1:45883").unwrap(),
        ),
        web,
        instance_id: TEST_INSTANCE_ID.to_owned(),
    };
    let router = app(state.clone(), true);

    TestApp { dir, state, router }
}

impl TestApp {
    fn with_origin(mut self, origin: &str) -> Self {
        self.state.oauth = crate::oauth::OAuthRuntime::production(
            crate::oauth::PublicOrigin::parse(origin).unwrap(),
        );
        self.router = app(self.state.clone(), true);
        self
    }

    async fn stop(self) {
        drop(self.router);
        if let Ok(db) = Arc::try_unwrap(self.state.db) {
            db.close().await;
        }
        let _ = std::fs::remove_dir_all(self.dir);
    }

    async fn add_attachment(
        &self,
        id: &str,
        file_name: &str,
        stored_name: &str,
        deleted: bool,
        data: Option<&[u8]>,
    ) {
        sqlx::query(
            "INSERT INTO task_attachments (id, task_id, file_name, stored_name, deleted_at)
             VALUES (?, 't1', ?, ?, ?)",
        )
        .bind(id)
        .bind(file_name)
        .bind(stored_name)
        .bind(if deleted {
            Some("2026-01-01T00:00:00.000Z")
        } else {
            None
        })
        .execute(self.state.db.pool())
        .await
        .unwrap();

        if let Some(data) = data {
            let prefix = id.get(..2).unwrap_or(id);
            let path = self
                .state
                .config
                .data
                .media()
                .join(prefix)
                .join(stored_name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, data).unwrap();
        }
    }

    async fn get(&self, uri: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        self.request(Method::GET, uri).await
    }

    async fn post(&self, uri: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        self.request(Method::POST, uri).await
    }

    async fn post_json(
        &self,
        uri: &str,
        body: &str,
        client: Option<&str>,
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        self.post_json_with_headers(uri, body, client, &[]).await
    }

    async fn post_json_with_headers(
        &self,
        uri: &str,
        body: &str,
        client: Option<&str>,
        extra_headers: &[(&str, &str)],
    ) -> (StatusCode, HeaderMap, Vec<u8>) {
        let mut builder = Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .extension(ConnectInfo::<SocketAddr>(PEER.parse().unwrap()));
        if let Some(client) = client {
            builder = builder.header(CLIENT_HEADER, client);
        }
        for (name, value) in extra_headers {
            builder = builder.header(*name, *value);
        }
        let request = builder.body(Body::from(body.to_owned())).unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, headers, body.to_vec())
    }

    async fn request(&self, method: Method, uri: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .body(Body::empty())
            .unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, headers, body.to_vec())
    }
}

fn header(headers: &HeaderMap, name: &str) -> String {
    headers
        .get(name)
        .unwrap_or_else(|| panic!("missing header {name}"))
        .to_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn serves_the_openapi_document_of_the_registry() {
    let app = test_app().await;
    let (status, headers, body) = app.get("/api/openapi.json").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "application/json");
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(value["openapi"], "3.1.0");
    let paths = value["paths"].as_object().unwrap();
    let operation_paths = metadata().iter().filter(|info| !info.webhook).count();
    let json_routes: std::collections::BTreeSet<&str> = crate::routes::ROUTES
        .iter()
        .filter(|route| matches!(route.transport, crate::routes::Transport::Json(_)))
        .map(|route| route.path)
        .collect();
    assert_eq!(paths.len(), operation_paths + json_routes.len());
    assert!(paths.contains_key("/api/accounts"));
    assert_eq!(paths["/api/accounts"]["get"]["operationId"], "account_list");
    assert_eq!(
        paths["/api/accounts"]["post"]["operationId"],
        "account_create"
    );
    assert_eq!(
        paths["/api/accounts/{username}"]["get"]["parameters"][0]["name"],
        "username"
    );
    assert!(paths.contains_key("/api/tasks_list"));
    assert!(paths.contains_key("/api/backups_restore"));
    assert!(paths.contains_key("/api/auth/login"));
    assert!(paths.contains_key("/api/health"));
}

mod accounts;
mod api;
mod auth;
mod media;
mod oauth;
mod sse;
