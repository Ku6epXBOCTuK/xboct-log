use super::*;
use crate::accounts::test_authority;
use crate::auth::{COOKIE_NAME, Password, TOKEN_HEADER, Username};
use xboct_log_core::{Db, InstanceRole};

const PASSWORD: &str = "correct horse battery";
const SECOND_PASSWORD: &str = "second correct horse";
const FINAL_PASSWORD: &str = "final correct horse";
const ORIGIN: &str = "http://127.0.0.1:45883";

fn username(name: &str) -> Username {
    Username::parse(name).unwrap()
}

async fn send(
    router: &Router,
    method: Method,
    uri: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .extension(ConnectInfo::<SocketAddr>(PEER.parse().unwrap()));
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let response = router
        .clone()
        .oneshot(builder.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, headers, body.to_vec())
}

async fn login(router: &Router, name: &str, password: &str) -> (String, String) {
    let (status, headers, body) = send(
        router,
        Method::POST,
        "/api/auth/login",
        &[],
        &serde_json::json!({ "username": name, "password": password }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "cache-control"), "no-store");
    let token = serde_json::from_slice::<Value>(&body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let cookie = headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    assert!(cookie.starts_with(&format!("{COOKIE_NAME}=")));
    (token, cookie)
}

async fn app_with_accounts() -> TestApp {
    let app = test_migrated_app().await.with_origin(ORIGIN);
    app.state
        .accounts
        .create_user(
            &test_authority(),
            &username("root"),
            Password::new(PASSWORD),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    app.state
        .accounts
        .create_user(
            &test_authority(),
            &username("alice"),
            Password::new(PASSWORD),
            InstanceRole::Member,
        )
        .await
        .unwrap();
    app
}

async fn machine_token(app: &TestApp, name: &str) -> String {
    app.state
        .accounts
        .create_user_token(&test_authority(), &username(name), "ci")
        .await
        .unwrap()
        .token
        .expose()
        .to_owned()
}

async fn insert_oauth_grant(app: &TestApp, name: &str, now: i64) {
    let db = Db::open(app.state.config.data.auth_db()).await.unwrap();
    let user_id: String = sqlx::query_scalar("SELECT id FROM users WHERE username = ?")
        .bind(name)
        .fetch_one(db.pool())
        .await
        .unwrap();
    let grant_id = format!("grant-{name}");
    let resource = format!("{ORIGIN}/mcp");
    sqlx::query("DELETE FROM oauth_tokens WHERE grant_id = ?")
        .bind(&grant_id)
        .execute(db.pool())
        .await
        .unwrap();
    sqlx::query("DELETE FROM oauth_grants WHERE id = ?")
        .bind(&grant_id)
        .execute(db.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO oauth_grants (
             id, user_id, client_id, client_name, scope, resource, created_at, last_used_at
         ) VALUES (?, ?, 'client-1', 'Test App', 'mcp', ?, ?, ?)",
    )
    .bind(&grant_id)
    .bind(&user_id)
    .bind(&resource)
    .bind(now)
    .bind(now)
    .execute(db.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO oauth_tokens (
             token_hash, grant_id, user_id, client_id, kind, scope, resource,
             created_at, expires_at
         ) VALUES (?, ?, ?, 'client-1', 'access', 'mcp', ?, ?, ?)",
    )
    .bind(format!("token-{name}"))
    .bind(&grant_id)
    .bind(&user_id)
    .bind(&resource)
    .bind(now)
    .bind(chrono::Utc::now().timestamp() + 3600)
    .execute(db.pool())
    .await
    .unwrap();
    db.close().await;
}

fn body_text(body: &[u8]) -> String {
    String::from_utf8(body.to_vec()).unwrap()
}

fn contains_secret(text: &str, secrets: &[&str]) -> bool {
    secrets.iter().any(|secret| text.contains(secret))
}

#[tokio::test]
async fn account_routes_require_remote_admin_session_origin_and_no_store() {
    let local = test_migrated_app().await;
    for (method, uri) in [
        (Method::GET, "/api/accounts"),
        (Method::POST, "/api/accounts"),
    ] {
        let (status, headers, _) = send(&local.router, method, uri, &[], "{}").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(header(&headers, "cache-control"), "no-store");
    }
    local.stop().await;

    let app = app_with_accounts().await;
    let (root_token, root_cookie) = login(&app.router, "root", PASSWORD).await;
    let (_, alice_cookie) = login(&app.router, "alice", PASSWORD).await;
    let (status, headers, _) = send(
        &app.router,
        Method::GET,
        "/api/accounts",
        &[("cookie", &root_cookie)],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "cache-control"), "no-store");

    let (status, _, _) = send(
        &app.router,
        Method::GET,
        "/api/accounts",
        &[("cookie", &alice_cookie)],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let root_session_token = root_token;
    let (status, _, _) = send(
        &app.router,
        Method::GET,
        "/api/accounts",
        &[(TOKEN_HEADER, &root_session_token)],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let root_machine = machine_token(&app, "root").await;
    let (status, _, _) = send(
        &app.router,
        Method::GET,
        "/api/accounts",
        &[(TOKEN_HEADER, &root_machine)],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = send(
        &app.router,
        Method::PUT,
        "/api/auth/password",
        &[(TOKEN_HEADER, &root_machine)],
        &serde_json::json!({
            "currentPassword": PASSWORD,
            "newPassword": FINAL_PASSWORD,
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let create = serde_json::json!({
        "username": "bob",
        "password": SECOND_PASSWORD,
        "role": "member",
    })
    .to_string();
    let (status, _, _) = send(
        &app.router,
        Method::POST,
        "/api/accounts",
        &[("cookie", &root_cookie)],
        &create,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = send(
        &app.router,
        Method::POST,
        "/api/accounts",
        &[("cookie", &root_cookie), ("origin", "https://evil.example")],
        &create,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, headers, body) = send(
        &app.router,
        Method::POST,
        "/api/accounts",
        &[("cookie", &root_cookie), ("origin", ORIGIN)],
        &create,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "cache-control"), "no-store");
    assert!(!contains_secret(&body_text(&body), &[SECOND_PASSWORD]));
    app.stop().await;
}

#[tokio::test]
async fn account_routes_revoke_credentials_and_change_own_password_without_leaking_secrets() {
    let app = app_with_accounts().await;
    let (_, root_cookie) = login(&app.router, "root", PASSWORD).await;
    let (alice_session, alice_cookie) = login(&app.router, "alice", PASSWORD).await;
    let (_, second_alice_cookie) = login(&app.router, "alice", PASSWORD).await;
    let alice_token = machine_token(&app, "alice").await;
    insert_oauth_grant(&app, "alice", 1_700_000_000).await;

    let (status, headers, body) = send(
        &app.router,
        Method::GET,
        "/api/accounts/alice",
        &[("cookie", &root_cookie)],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "cache-control"), "no-store");
    let details: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(details["username"], "alice");
    assert_eq!(details["tokens"][0]["name"], "ci");
    assert_eq!(details["apps"][0]["clientName"], "Test App");
    assert_eq!(details["sessions"].as_array().unwrap().len(), 2);
    let details_text = body_text(&body);
    assert!(!contains_secret(
        &details_text,
        &[
            PASSWORD,
            &alice_token,
            &alice_session,
            "password_hash",
            "token_hash"
        ]
    ));

    let (status, _, body) = send(
        &app.router,
        Method::POST,
        "/api/accounts/alice/password-reset",
        &[("cookie", &root_cookie), ("origin", ORIGIN)],
        &serde_json::json!({ "password": SECOND_PASSWORD }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!contains_secret(&body_text(&body), &[SECOND_PASSWORD]));
    let (status, _, _) = send(
        &app.router,
        Method::POST,
        "/api/auth/login",
        &[],
        &serde_json::json!({ "username": "alice", "password": PASSWORD }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send(
        &app.router,
        Method::GET,
        "/api/accounts",
        &[("cookie", &alice_cookie)],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send(
        &app.router,
        Method::POST,
        "/api/tasks_list",
        &[(TOKEN_HEADER, &alice_token)],
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, _, body) = send(
        &app.router,
        Method::GET,
        "/api/accounts/alice",
        &[("cookie", &root_cookie)],
        "",
    )
    .await;
    let details: Value = serde_json::from_slice(&body).unwrap();
    assert!(details["sessions"].as_array().unwrap().is_empty());
    assert!(details["tokens"].as_array().unwrap().is_empty());
    assert!(details["apps"].as_array().unwrap().is_empty());

    let (_, alice_cookie) = login(&app.router, "alice", SECOND_PASSWORD).await;
    let (status, _, _) = send(
        &app.router,
        Method::DELETE,
        "/api/accounts/alice/sessions",
        &[("cookie", &root_cookie), ("origin", ORIGIN)],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send(
        &app.router,
        Method::GET,
        "/api/accounts",
        &[("cookie", &alice_cookie)],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let alice_token = machine_token(&app, "alice").await;
    insert_oauth_grant(&app, "alice", 1_700_000_001).await;
    let (status, _, _) = send(
        &app.router,
        Method::DELETE,
        "/api/accounts/alice/tokens-and-oauth-grants",
        &[("cookie", &root_cookie), ("origin", ORIGIN)],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send(
        &app.router,
        Method::POST,
        "/api/tasks_list",
        &[(TOKEN_HEADER, &alice_token)],
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, _, body) = send(
        &app.router,
        Method::GET,
        "/api/accounts/alice",
        &[("cookie", &root_cookie)],
        "",
    )
    .await;
    let details: Value = serde_json::from_slice(&body).unwrap();
    assert!(details["tokens"].as_array().unwrap().is_empty());
    assert!(details["apps"].as_array().unwrap().is_empty());

    let (_, current_cookie) = login(&app.router, "alice", SECOND_PASSWORD).await;
    let (_, other_cookie) = login(&app.router, "alice", SECOND_PASSWORD).await;
    let alice_token = machine_token(&app, "alice").await;
    insert_oauth_grant(&app, "alice", 1_700_000_002).await;
    let change = serde_json::json!({
        "currentPassword": SECOND_PASSWORD,
        "newPassword": FINAL_PASSWORD,
    })
    .to_string();
    let (status, _, _) = send(
        &app.router,
        Method::PUT,
        "/api/auth/password",
        &[("cookie", &current_cookie), ("origin", ORIGIN)],
        &serde_json::json!({
            "currentPassword": "wrong correct horse",
            "newPassword": FINAL_PASSWORD,
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, headers, body) = send(
        &app.router,
        Method::PUT,
        "/api/auth/password",
        &[("cookie", &current_cookie), ("origin", ORIGIN)],
        &change,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "cache-control"), "no-store");
    assert!(!contains_secret(
        &body_text(&body),
        &[SECOND_PASSWORD, FINAL_PASSWORD]
    ));
    let (status, _, _) = send(
        &app.router,
        Method::GET,
        "/api/accounts",
        &[("cookie", &current_cookie)],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = send(
        &app.router,
        Method::GET,
        "/api/accounts",
        &[("cookie", &other_cookie)],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send(
        &app.router,
        Method::POST,
        "/api/tasks_list",
        &[(TOKEN_HEADER, &alice_token)],
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send(
        &app.router,
        Method::POST,
        "/api/auth/login",
        &[],
        &serde_json::json!({ "username": "alice", "password": SECOND_PASSWORD }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = send(
        &app.router,
        Method::POST,
        "/api/auth/login",
        &[],
        &serde_json::json!({ "username": "alice", "password": FINAL_PASSWORD }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let request_rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT op, params, COALESCE(error_message, '') FROM request_log")
            .fetch_all(app.state.db.pool())
            .await
            .unwrap();
    let activity_rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT op, fields, changes FROM activity")
            .fetch_all(app.state.db.pool())
            .await
            .unwrap();
    let journal = format!("{request_rows:?}\n{activity_rows:?}");
    assert!(!contains_secret(
        &journal,
        &[
            PASSWORD,
            SECOND_PASSWORD,
            FINAL_PASSWORD,
            &alice_token,
            &alice_session,
            &alice_cookie,
            &second_alice_cookie,
        ]
    ));
    app.stop().await;
}
