use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::ConnectInfo;

use super::*;
use crate::accounts::test_authority;
use crate::auth::{AuthRuntime, COOKIE_NAME, Password, TOKEN_HEADER, Username};
use xboct_log_core::ProjectId;

const PASSWORD: &str = "correct horse battery";

fn user(name: &str) -> Username {
    Username::parse(name).unwrap()
}

async fn call(
    router: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    cookie: Option<&str>,
    body: &str,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    call_from(PEER, router, method, uri, token, cookie, body).await
}

async fn call_from(
    peer: &str,
    router: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    cookie: Option<&str>,
    body: &str,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .extension(ConnectInfo::<SocketAddr>(peer.parse().unwrap()));
    if let Some(token) = token {
        builder = builder.header(TOKEN_HEADER, token);
    }
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, format!("{COOKIE_NAME}={cookie}"));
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

async fn call_with_headers(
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

async fn required_app(name: &str) -> (TestApp, Router, String) {
    required_app_with_origin(name, "http://127.0.0.1:45883").await
}

async fn required_app_with_origin(name: &str, origin: &str) -> (TestApp, Router, String) {
    let test = test_migrated_app().await.with_origin(origin);
    let actor = test
        .state
        .accounts
        .create_user(
            &test_authority(),
            &user(name),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Admin,
        )
        .await
        .unwrap();
    let router = crate::app(test.state.clone(), true);
    (test, router, actor.name)
}

async fn request_from(
    router: &Router,
    method: Method,
    uri: &str,
    peer: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .extension(ConnectInfo::<SocketAddr>(peer.parse().unwrap()));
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

async fn login_from(
    router: &Router,
    peer: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    request_from(router, Method::POST, "/api/auth/login", peer, headers, body).await
}

fn login_body(name: &str) -> String {
    login_with(name, PASSWORD)
}

fn login_with(name: &str, password: &str) -> String {
    serde_json::json!({"username": name, "password": password}).to_string()
}

async fn sign_in(router: &Router, name: &str, password: &str) -> (StatusCode, Vec<u8>) {
    let (status, _, body) = call(
        router,
        Method::POST,
        "/api/auth/login",
        None,
        None,
        &login_with(name, password),
    )
    .await;
    (status, body)
}

#[tokio::test]
async fn local_mode_keeps_every_route_open() {
    let app = test_migrated_app().await;
    let (status, _, _) = app.get("/api/health").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = app.post_json("/api/tasks_list", "{}", None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = app.get("/api/auth/state").await;
    assert_eq!(status, StatusCode::OK);
    let state: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(state["mode"], "local");
    assert_eq!(state["origin"], app.state.oauth.origin.as_str());
    let (status, _, _) = app
        .post_json("/api/auth/login", &login_body("nobody"), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    app.stop().await;
}

#[tokio::test]
async fn required_mode_needs_a_session_for_protected_routes() {
    let (app, router, name) = required_app("alice").await;
    let (status, _, _) = call(&router, Method::GET, "/api/health", None, None, "").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, body) = call(
        &router,
        Method::POST,
        "/api/repo_keys",
        None,
        None,
        r#"{"values":["https://GitHub.com/Acme/Hooks.git","github.com/acme"]}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let keys: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        keys["keys"],
        serde_json::json!(["github.com/acme/hooks", null])
    );
    let (status, _, _) = call(&router, Method::POST, "/api/tasks_list", None, None, "{}").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some("bad-token"),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, headers, body) = call(
        &router,
        Method::POST,
        "/api/auth/login",
        None,
        None,
        &login_body("Alice"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    let token = value["token"].as_str().unwrap().to_owned();
    assert_eq!(value["username"], name);
    let cookie = header(&headers, "set-cookie");
    assert!(cookie.contains("HttpOnly"), "{cookie}");
    assert!(cookie.contains("SameSite=Lax"), "{cookie}");
    assert!(!cookie.contains("Secure"), "{cookie}");

    let (status, _, body) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(&token),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let (status, _, body) = call(
        &router,
        Method::GET,
        "/api/auth/state",
        None,
        Some(&token),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(value["mode"], "required");
    assert_eq!(value["origin"], app.state.oauth.origin.as_str());
    assert_eq!(value["session"]["username"], name);

    let (status, _, body) = call(
        &router,
        Method::POST,
        "/api/projects_create",
        Some(&token),
        None,
        r#"{"name":"Auth test","prefix":"AUT"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let actor: Option<String> =
        sqlx::query_scalar("SELECT actor FROM activity ORDER BY id DESC LIMIT 1")
            .fetch_optional(app.state.db.pool())
            .await
            .unwrap();
    assert_eq!(actor.as_deref(), Some(name.as_str()));
    app.stop().await;
}

#[tokio::test]
async fn login_under_another_user_revokes_the_presented_session() {
    let (app, router, _) = required_app("alice").await;
    app.state
        .accounts
        .create_user(
            &test_authority(),
            &user("bob"),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .unwrap();

    let (_, _, body) = call(
        &router,
        Method::POST,
        "/api/auth/login",
        None,
        None,
        &login_body("alice"),
    )
    .await;
    let first: Value = serde_json::from_slice(&body).unwrap();
    let alice_token = first["token"].as_str().unwrap().to_owned();

    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/auth/login",
        None,
        Some(&alice_token),
        &login_with("bob", "wrong password"),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(&alice_token),
        None,
        "{}",
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a failed login keeps the old session"
    );

    let (status, _, body) = call(
        &router,
        Method::POST,
        "/api/auth/login",
        None,
        Some(&alice_token),
        &login_body("bob"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let second: Value = serde_json::from_slice(&body).unwrap();
    let bob_token = second["token"].as_str().unwrap().to_owned();

    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(&alice_token),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(&bob_token),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    app.stop().await;
}

#[tokio::test]
async fn logout_revokes_the_token() {
    let (_app, router, _) = required_app("bob").await;
    let (_, _, body) = call(
        &router,
        Method::POST,
        "/api/auth/login",
        None,
        None,
        &login_body("bob"),
    )
    .await;
    let value: Value = serde_json::from_slice(&body).unwrap();
    let token = value["token"].as_str().unwrap();
    let (status, headers, _) = call(
        &router,
        Method::POST,
        "/api/auth/logout",
        None,
        Some(token),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(header(&headers, "set-cookie").contains("Max-Age=0"));
    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(token),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn proxied_https_login_sets_a_secure_cookie_even_when_host_is_loopback() {
    let (_app, router, _) = required_app_with_origin("eve", "https://tracker.example").await;
    let (status, headers, _) = login_from(
        &router,
        PEER,
        &[
            ("host", "127.0.0.1:45883"),
            ("x-forwarded-proto", "https"),
            ("x-forwarded-for", "203.0.113.5"),
        ],
        &login_body("eve"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cookie = header(&headers, "set-cookie");
    assert!(cookie.contains("Secure"), "{cookie}");
}

#[tokio::test]
async fn host_header_does_not_decide_cookie_security() {
    let (_app, router, _) = required_app_with_origin("eve", "https://tracker.example").await;
    let (status, headers, _) = login_from(
        &router,
        PEER,
        &[("host", "tracker.example:45883")],
        &login_body("eve"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cookie = header(&headers, "set-cookie");
    assert!(!cookie.contains("Secure"), "{cookie}");
}

#[tokio::test]
async fn direct_non_loopback_login_is_refused_without_a_session() {
    let (_app, router, _) = required_app_with_origin("eve", "https://tracker.example").await;
    let (status, headers, body) = login_from(
        &router,
        "192.0.2.20:41000",
        &[
            ("host", "tracker.example"),
            ("x-forwarded-proto", "https"),
            ("x-forwarded-for", "198.51.100.7"),
        ],
        &login_body("eve"),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(headers.get(header::SET_COOKIE).is_none());
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert!(value.get("token").is_none());
}

#[tokio::test]
async fn proxied_http_or_missing_proto_cannot_open_a_session() {
    let (_app, router, _) = required_app_with_origin("eve", "https://tracker.example").await;
    let cases = [
        vec![
            ("x-forwarded-proto", "http"),
            ("x-forwarded-for", "198.51.100.7"),
        ],
        vec![("x-forwarded-for", "198.51.100.7")],
        vec![
            ("x-forwarded-proto", "gopher"),
            ("x-forwarded-for", "198.51.100.7"),
        ],
    ];
    for headers in cases {
        let (status, response_headers, _) =
            login_from(&router, PEER, &headers, &login_body("eve")).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{headers:?}");
        assert!(response_headers.get(header::SET_COOKIE).is_none());
    }
}

#[tokio::test]
async fn proxied_logout_clears_the_cookie_with_secure() {
    let (_app, router, _) = required_app_with_origin("eve", "https://tracker.example").await;
    let (status, headers, _) = login_from(
        &router,
        PEER,
        &[
            ("x-forwarded-proto", "https"),
            ("x-forwarded-for", "203.0.113.5"),
        ],
        &login_body("eve"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cookie = header(&headers, "set-cookie");
    let token = cookie
        .split(';')
        .next()
        .unwrap()
        .strip_prefix(&format!("{COOKIE_NAME}="))
        .unwrap()
        .to_owned();
    let cookie_header = format!("{COOKIE_NAME}={token}");
    let (status, headers, _) = request_from(
        &router,
        Method::POST,
        "/api/auth/logout",
        PEER,
        &[
            ("x-forwarded-proto", "https"),
            ("x-forwarded-for", "203.0.113.5"),
            ("cookie", cookie_header.as_str()),
        ],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cookie = header(&headers, "set-cookie");
    assert!(cookie.contains("Max-Age=0"), "{cookie}");
    assert!(cookie.contains("Secure"), "{cookie}");
}

#[tokio::test]
async fn adding_a_user_switches_mode_on_the_next_request() {
    let app = test_migrated_app().await;
    let external = AuthRuntime::open(
        &app.state.config,
        Arc::new(crate::accounts::DatabaseProjects::new(app.state.db.clone())),
    )
    .await
    .unwrap();
    external
        .accounts()
        .create_user(
            &test_authority(),
            &user("alice"),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Admin,
        )
        .await
        .unwrap();

    let (status, _, body) = app.get("/api/auth/state").await;
    assert_eq!(status, StatusCode::OK);
    let state: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(state["mode"], "required");
    assert_eq!(state["origin"], app.state.oauth.origin.as_str());
    assert_eq!(state["session"], Value::Null);

    let (status, _, _) = app.post_json("/api/tasks_list", "{}", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    external.close().await;
    app.stop().await;
}

#[tokio::test]
async fn resetting_a_password_revokes_the_session_on_the_next_request() {
    let (app, router, _) = required_app("alice").await;
    let token = sign_in_token(&router, "alice").await;
    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(&token),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let external = AuthRuntime::open(
        &app.state.config,
        Arc::new(crate::accounts::DatabaseProjects::new(app.state.db.clone())),
    )
    .await
    .unwrap();
    external
        .accounts()
        .reset_password(
            &test_authority(),
            &user("alice"),
            Password::new("another correct horse"),
        )
        .await
        .unwrap();
    external.close().await;

    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(&token),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    app.stop().await;
}

#[tokio::test]
async fn stateless_routes_do_not_read_the_auth_database() {
    let app = test_migrated_app().await;
    app.state.auth.close().await;

    let (status, _, _) = app.get("/api/health").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = app.get("/").await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, _) = app.post_json("/api/tasks_list", "{}", None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    app.stop().await;
}

#[tokio::test]
async fn a_fresh_data_folder_starts_in_local_mode() {
    let app = test_migrated_app().await;
    assert_eq!(app.state.auth.mode().await.unwrap(), AuthMode::Local);
    app.stop().await;
}

#[tokio::test]
async fn unknown_login_and_wrong_password_share_one_response_and_budget() {
    let (app, router, _) = required_app("alice").await;
    let (unknown_status, unknown_body) = sign_in(&router, "ghost", "wrong password").await;
    let (wrong_status, wrong_body) = sign_in(&router, "alice", "wrong password").await;
    assert_eq!(unknown_status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong_status, StatusCode::UNAUTHORIZED);
    assert_eq!(unknown_body, wrong_body);

    for _ in 0..9 {
        let (status, _) = sign_in(&router, "ghost", "wrong password").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, _) = sign_in(&router, "ghost", PASSWORD).await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "unknown attempts must consume the budget"
    );
    app.stop().await;
}

#[tokio::test]
async fn throttles_a_user_only_from_the_source_that_failed() {
    let (app, router, _) = required_app("alice").await;
    for _ in 0..10 {
        let (status, _) = sign_in(&router, "alice", "wrong password").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, headers, _) = call(
        &router,
        Method::POST,
        "/api/auth/login",
        None,
        None,
        &login_body("alice"),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(header(&headers, "retry-after").parse::<i64>().unwrap() >= 1);

    let (status, _, body) = call_from(
        "127.0.0.2:41000",
        &router,
        Method::POST,
        "/api/auth/login",
        None,
        None,
        &login_body("alice"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    app.stop().await;
}

#[tokio::test]
async fn throttles_a_proxied_client_by_forwarded_address() {
    let (_app, router, _) = required_app_with_origin("alice", "https://tracker.example").await;
    let headers = [
        ("x-forwarded-proto", "https"),
        ("x-forwarded-for", "198.51.100.7"),
    ];
    for _ in 0..10 {
        let (status, _, _) =
            login_from(&router, PEER, &headers, &login_with("alice", "wrong")).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, response_headers, _) =
        login_from(&router, PEER, &headers, &login_body("alice")).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(
        header(&response_headers, "retry-after")
            .parse::<i64>()
            .unwrap()
            >= 1
    );

    let (status, response_headers, _) = login_from(
        &router,
        PEER,
        &[
            ("x-forwarded-proto", "https"),
            ("x-forwarded-for", "198.51.100.8"),
        ],
        &login_body("alice"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(header(&response_headers, "set-cookie").contains("Secure"));
}

#[tokio::test]
async fn a_successful_login_clears_the_user_budget() {
    let (app, router, _) = required_app("alice").await;
    for _ in 0..2 {
        for _ in 0..9 {
            let (status, _) = sign_in(&router, "alice", "wrong password").await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
        }
        let (status, _) = sign_in(&router, "alice", PASSWORD).await;
        assert_eq!(status, StatusCode::OK);
    }
    app.stop().await;
}

#[tokio::test]
async fn clearing_attempts_lifts_a_lockout() {
    let (app, router, _) = required_app("alice").await;
    for _ in 0..10 {
        let (status, _) = sign_in(&router, "alice", "wrong password").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(
        sign_in(&router, "alice", PASSWORD).await.0,
        StatusCode::TOO_MANY_REQUESTS
    );

    app.state
        .accounts
        .reset_password(
            &test_authority(),
            &user("alice"),
            Password::new("another password"),
        )
        .await
        .unwrap();
    assert_eq!(
        sign_in(&router, "alice", "another password").await.0,
        StatusCode::OK
    );
    app.stop().await;
}

async fn grant_project_role(
    test: &TestApp,
    username: &str,
    project_id: &str,
    role: xboct_log_core::ProjectRole,
) {
    test.state
        .accounts
        .grant_project_role(
            &test_authority(),
            &user(username),
            &ProjectId::new(project_id),
            role,
        )
        .await
        .unwrap();
}

async fn sign_in_token(router: &Router, name: &str) -> String {
    let (status, body) = sign_in(router, name, PASSWORD).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let value: Value = serde_json::from_slice(&body).unwrap();
    value["token"].as_str().unwrap().to_owned()
}

async fn post_json_token(
    router: &Router,
    token: &str,
    uri: &str,
    body: serde_json::Value,
) -> (StatusCode, Value) {
    let (status, _, body) = call(
        router,
        Method::POST,
        uri,
        Some(token),
        None,
        &body.to_string(),
    )
    .await;
    let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, value)
}

#[tokio::test]
async fn project_roles_limit_reads_and_writes() {
    let (test, router, _) = required_app("root").await;
    let root_token = sign_in_token(&router, "root").await;
    let (status, project_a) = post_json_token(
        &router,
        &root_token,
        "/api/projects_create",
        serde_json::json!({"name": "Alpha", "prefix": "ALP"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, project_b) = post_json_token(
        &router,
        &root_token,
        "/api/projects_create",
        serde_json::json!({"name": "Beta", "prefix": "BET"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let a_id = project_a["id"].as_str().unwrap().to_owned();
    let b_id = project_b["id"].as_str().unwrap().to_owned();
    let (status, task_a) = post_json_token(
        &router,
        &root_token,
        "/api/tasks_create",
        serde_json::json!({"project_id": a_id, "title": "Alpha task"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, task_b) = post_json_token(
        &router,
        &root_token,
        "/api/tasks_create",
        serde_json::json!({"project_id": b_id, "title": "Beta task"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let key_a = task_a["id"].as_str().unwrap().to_owned();
    let key_b = task_b["id"].as_str().unwrap().to_owned();
    test.state
        .accounts
        .create_user(
            &test_authority(),
            &user("bob"),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .unwrap();
    grant_project_role(&test, "bob", &a_id, xboct_log_core::ProjectRole::Read).await;
    let bob_token = sign_in_token(&router, "bob").await;
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_get",
        serde_json::json!({"task_id": key_a}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_get",
        serde_json::json!({"task_id": key_b}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, list) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_list",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], key_a);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_update",
        serde_json::json!({"task_id": key_a, "title": "Changed"}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_update",
        serde_json::json!({"task_id": key_b, "title": "Changed"}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_create",
        serde_json::json!({"project_id": a_id, "title": "Forbidden create"}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    grant_project_role(&test, "bob", &a_id, xboct_log_core::ProjectRole::Write).await;
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_update",
        serde_json::json!({"task_id": key_a, "title": "Changed"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_create",
        serde_json::json!({"project_id": a_id, "title": "Allowed create"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_move",
        serde_json::json!({"task_id": key_a, "project_id": b_id}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_add_link",
        serde_json::json!({"task_id": key_a, "link_type": "relates_to", "target": key_b}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/projects_create",
        serde_json::json!({"name": "Gamma", "prefix": "GAM"}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    test.state
        .accounts
        .remove_project_grant(&test_authority(), &user("bob"), &ProjectId::new(&a_id))
        .await
        .unwrap();
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_get",
        serde_json::json!({"task_id": key_a}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, list) = post_json_token(
        &router,
        &bob_token,
        "/api/tasks_list",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["items"].as_array().unwrap().len(), 0);
    test.stop().await;
}

#[tokio::test]
async fn forbidden_create_is_not_cached_by_idempotency() {
    let (test, router, _) = required_app("root").await;
    let root_token = sign_in_token(&router, "root").await;
    let (_, project) = post_json_token(
        &router,
        &root_token,
        "/api/projects_create",
        serde_json::json!({"name": "Alpha", "prefix": "ALP"}),
    )
    .await;
    let project_id = project["id"].as_str().unwrap().to_owned();
    test.state
        .accounts
        .create_user(
            &test_authority(),
            &user("bob"),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .unwrap();
    grant_project_role(&test, "bob", &project_id, xboct_log_core::ProjectRole::Read).await;
    let bob_token = sign_in_token(&router, "bob").await;
    let body = serde_json::json!({"project_id": project_id, "title": "Retry task"});
    let (status, _) = post_json_token(&router, &bob_token, "/api/tasks_create", body.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    grant_project_role(
        &test,
        "bob",
        &project_id,
        xboct_log_core::ProjectRole::Write,
    )
    .await;
    let (status, _) = post_json_token(&router, &bob_token, "/api/tasks_create", body).await;
    assert_eq!(status, StatusCode::OK);
    test.stop().await;
}

#[tokio::test]
async fn plans_reject_items_from_foreign_projects() {
    let (test, router, _) = required_app("root").await;
    let root_token = sign_in_token(&router, "root").await;
    let (_, project_a) = post_json_token(
        &router,
        &root_token,
        "/api/projects_create",
        serde_json::json!({"name": "Alpha", "prefix": "ALP"}),
    )
    .await;
    let (_, project_b) = post_json_token(
        &router,
        &root_token,
        "/api/projects_create",
        serde_json::json!({"name": "Beta", "prefix": "BET"}),
    )
    .await;
    let (_, plan) = post_json_token(
        &router,
        &root_token,
        "/api/plans_create",
        serde_json::json!({"name": "Roadmap"}),
    )
    .await;
    let plan_id = plan["id"].as_str().unwrap().to_owned();
    let (_, task_a) = post_json_token(
        &router,
        &root_token,
        "/api/tasks_create",
        serde_json::json!({"project_id": project_a["id"], "title": "Own task"}),
    )
    .await;
    let (status, _) = post_json_token(
        &router,
        &root_token,
        "/api/plans_items_add",
        serde_json::json!({"plan_id": plan_id, "task_ids": [task_a["id"]]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, task_b) = post_json_token(
        &router,
        &root_token,
        "/api/tasks_create",
        serde_json::json!({"project_id": project_b["id"], "title": "Foreign task"}),
    )
    .await;
    test.state
        .accounts
        .create_user(
            &test_authority(),
            &user("bob"),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .unwrap();
    grant_project_role(
        &test,
        "bob",
        project_a["id"].as_str().unwrap(),
        xboct_log_core::ProjectRole::Write,
    )
    .await;
    let bob_token = sign_in_token(&router, "bob").await;
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/plans_items_add",
        serde_json::json!({"plan_id": plan_id, "task_ids": [task_b["id"]]}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    test.stop().await;
}

#[tokio::test]
async fn documents_and_media_respect_project_read_grants() {
    let (test, router, _) = required_app("root").await;
    let root_token = sign_in_token(&router, "root").await;
    let (_, project_a) = post_json_token(
        &router,
        &root_token,
        "/api/projects_create",
        serde_json::json!({"name": "Alpha", "prefix": "ALP"}),
    )
    .await;
    let (_, project_b) = post_json_token(
        &router,
        &root_token,
        "/api/projects_create",
        serde_json::json!({"name": "Beta", "prefix": "BET"}),
    )
    .await;
    let (_, task_b) = post_json_token(
        &router,
        &root_token,
        "/api/tasks_create",
        serde_json::json!({"project_id": project_b["id"], "title": "Beta task"}),
    )
    .await;
    let (_, doc_a) = post_json_token(        &router,        &root_token,        "/api/documents_create",        serde_json::json!({            "project_id": project_a["id"],            "kind": "spec",            "title": "Alpha doc",            "body": "alpha"        }),    )    .await;
    let (_, doc_b) = post_json_token(        &router,        &root_token,        "/api/documents_create",        serde_json::json!({            "project_id": project_b["id"],            "kind": "spec",            "title": "Beta doc",            "body": "beta"        }),    )    .await;
    let (status, attachment) = post_json_token(        &router,        &root_token,        "/api/attachments_add",        serde_json::json!({            "task_id": task_b["id"],            "filename": "note.txt",            "content_base64": "aGVsbG8="        }),    )    .await;
    assert_eq!(status, StatusCode::OK);
    let attachment_id = attachment["item"]["id"].as_str().unwrap().to_owned();
    test.state
        .accounts
        .create_user(
            &test_authority(),
            &user("bob"),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .unwrap();
    grant_project_role(
        &test,
        "bob",
        project_a["id"].as_str().unwrap(),
        xboct_log_core::ProjectRole::Read,
    )
    .await;
    let bob_token = sign_in_token(&router, "bob").await;
    let (status, list) = post_json_token(
        &router,
        &bob_token,
        "/api/documents_list",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], doc_a["id"]);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/documents_get",
        serde_json::json!({"document_id": doc_b["id"]}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/documents_update",
        serde_json::json!({"document_id": doc_a["id"], "title": "Changed"}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = call(
        &router,
        Method::GET,
        &format!("/media/{attachment_id}"),
        Some(&bob_token),
        None,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    grant_project_role(
        &test,
        "bob",
        project_b["id"].as_str().unwrap(),
        xboct_log_core::ProjectRole::Read,
    )
    .await;
    let (status, _, body) = call(
        &router,
        Method::GET,
        &format!("/media/{attachment_id}"),
        Some(&bob_token),
        None,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"hello");
    test.stop().await;
}

#[tokio::test]
async fn members_manage_plan_items_but_not_plan_metadata() {
    let (test, router, _) = required_app("root").await;
    let root_token = sign_in_token(&router, "root").await;
    let (_, project) = post_json_token(
        &router,
        &root_token,
        "/api/projects_create",
        serde_json::json!({"name": "Alpha", "prefix": "ALP"}),
    )
    .await;
    let project_id = project["id"].as_str().unwrap().to_owned();
    let (_, task) = post_json_token(
        &router,
        &root_token,
        "/api/tasks_create",
        serde_json::json!({"project_id": project_id, "title": "First"}),
    )
    .await;
    let (_, task2) = post_json_token(
        &router,
        &root_token,
        "/api/tasks_create",
        serde_json::json!({"project_id": project_id, "title": "Second"}),
    )
    .await;
    let (_, plan) = post_json_token(
        &router,
        &root_token,
        "/api/plans_create",
        serde_json::json!({"name": "Roadmap", "status": "active"}),
    )
    .await;
    let plan_id = plan["id"].as_str().unwrap().to_owned();
    let (_, empty_plan) = post_json_token(
        &router,
        &root_token,
        "/api/plans_create",
        serde_json::json!({"name": "Empty"}),
    )
    .await;
    let empty_plan_id = empty_plan["id"].as_str().unwrap().to_owned();
    let (status, _) = post_json_token(
        &router,
        &root_token,
        "/api/plans_items_add",
        serde_json::json!({"plan_id": plan_id, "task_ids": [task["id"]]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, document) = post_json_token(        &router,        &root_token,        "/api/documents_create",        serde_json::json!({            "project_id": project_id,            "kind": "spec",            "title": "Spec",            "body": "text"        }),    )    .await;
    test.state
        .accounts
        .create_user(
            &test_authority(),
            &user("bob"),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .unwrap();
    grant_project_role(
        &test,
        "bob",
        &project_id,
        xboct_log_core::ProjectRole::Write,
    )
    .await;
    let bob_token = sign_in_token(&router, "bob").await;
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/plans_get",
        serde_json::json!({"plan_id": plan_id}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/plans_get",
        serde_json::json!({"plan_id": empty_plan_id}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, listed) = post_json_token(
        &router,
        &bob_token,
        "/api/plans_list",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<&str> = listed["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Roadmap"]);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/plans_notes_list",
        serde_json::json!({"plan_id": plan_id}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/plans_notes_list",
        serde_json::json!({"plan_id": empty_plan_id}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for (path, body) in [
        (
            "/api/plans_create",
            serde_json::json!({"name": "Member plan"}),
        ),
        (
            "/api/plans_update",
            serde_json::json!({"plan_id": plan_id, "name": "Changed"}),
        ),
        ("/api/plans_delete", serde_json::json!({"plan_id": plan_id})),
        (
            "/api/plans_reorder",
            serde_json::json!({"plan_id": plan_id, "task_ids": [task["id"]]}),
        ),
        (
            "/api/plans_notes_add",
            serde_json::json!({"plan_id": plan_id, "task_id": task["id"], "body": "note"}),
        ),
        (
            "/api/plans_documents_link",
            serde_json::json!({"plan_id": plan_id, "document_id": document["id"]}),
        ),
    ] {
        let (status, _) = post_json_token(&router, &bob_token, path, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/plans_items_add",
        serde_json::json!({"plan_id": plan_id, "task_ids": [task2["id"]]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/plans_items_remove",
        serde_json::json!({"plan_id": plan_id, "task_id": task2["id"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    test.stop().await;
}

#[tokio::test]
async fn fresh_migration_creates_no_admin_accounts() {
    let test = test_migrated_app().await;
    assert_eq!(test.state.auth.admin_count().await.unwrap(), 0);
    assert!(
        test.state
            .accounts
            .list_accounts(&test_authority(),)
            .await
            .unwrap()
            .is_empty()
    );
    test.stop().await;
}

#[tokio::test]
async fn writers_create_and_restore_tags_but_only_admins_archive_or_rename() {
    let (test, router, _) = required_app("root").await;
    let root_token = sign_in_token(&router, "root").await;
    let (status, project) = post_json_token(
        &router,
        &root_token,
        "/api/projects_create",
        serde_json::json!({"name": "Alpha", "prefix": "ALP"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let project_id = project["id"].as_str().unwrap().to_owned();
    test.state
        .accounts
        .create_user(
            &test_authority(),
            &user("bob"),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .unwrap();
    let bob_token = sign_in_token(&router, "bob").await;
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tags_create",
        serde_json::json!({"name": "nope"}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = post_json_token(
        &router,
        &root_token,
        "/api/tags_create",
        serde_json::json!({"name": "old"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = post_json_token(
        &router,
        &root_token,
        "/api/tags_update",
        serde_json::json!({"name": "old", "patch": {"archived": true}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tags_update",
        serde_json::json!({"name": "old", "patch": {"archived": false}}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    grant_project_role(&test, "bob", &project_id, xboct_log_core::ProjectRole::Read).await;
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tags_create",
        serde_json::json!({"name": "read-only"}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    grant_project_role(
        &test,
        "bob",
        &project_id,
        xboct_log_core::ProjectRole::Write,
    )
    .await;
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tags_create",
        serde_json::json!({"name": "fresh"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, restored) = post_json_token(
        &router,
        &bob_token,
        "/api/tags_update",
        serde_json::json!({"name": "old", "patch": {"archived": false}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(restored["archived"], false);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tags_update",
        serde_json::json!({"name": "fresh", "patch": {"archived": true}}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = post_json_token(
        &router,
        &bob_token,
        "/api/tags_rename",
        serde_json::json!({"name": "fresh", "new_name": "renamed"}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = post_json_token(        &router,        &bob_token,        "/api/tasks_create",        serde_json::json!({            "project_id": project_id,            "title": "Tagged task",            "tags": ["newtag"]        }),    )    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, dictionary) = post_json_token(
        &router,
        &bob_token,
        "/api/tags_dictionary",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let names = dictionary["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    assert!(names.contains(&"old"), "{names:?}");
    assert!(names.contains(&"newtag"), "{names:?}");
    test.stop().await;
}

#[tokio::test]
async fn last_admin_cannot_be_demoted() {
    let (test, _, _) = required_app("root").await;
    let error = test
        .state
        .accounts
        .set_instance_role(
            &test_authority(),
            &user("root"),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .expect_err("last admin demote");
    assert_eq!(error.kind(), xboct_log_core::AppErrorKind::Conflict);
    assert_eq!(test.state.auth.admin_count().await.unwrap(), 1);
    test.state
        .accounts
        .create_user(
            &test_authority(),
            &user("second"),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Admin,
        )
        .await
        .unwrap();
    test.state
        .accounts
        .set_instance_role(
            &test_authority(),
            &user("root"),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .unwrap();
    assert_eq!(test.state.auth.admin_count().await.unwrap(), 1);
    let error = test
        .state
        .accounts
        .set_instance_role(
            &test_authority(),
            &user("second"),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .expect_err("last admin demote");
    assert_eq!(error.kind(), xboct_log_core::AppErrorKind::Conflict);
    let error = test
        .state
        .accounts
        .set_instance_role(
            &test_authority(),
            &user("missing"),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .expect_err("missing user");
    assert_eq!(error.kind(), xboct_log_core::AppErrorKind::NotFound);
    test.stop().await;
}

#[tokio::test]
async fn project_grant_requires_an_existing_project() {
    let (test, _, _) = required_app("root").await;
    test.state
        .accounts
        .create_user(
            &test_authority(),
            &user("bob"),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .unwrap();
    let error = test
        .state
        .accounts
        .grant_project_role(
            &test_authority(),
            &user("bob"),
            &ProjectId::new("missing"),
            xboct_log_core::ProjectRole::Read,
        )
        .await
        .expect_err("unknown project");
    assert_eq!(error.kind(), xboct_log_core::AppErrorKind::NotFound);
    let account = test
        .state
        .accounts
        .list_accounts(&test_authority())
        .await
        .unwrap()
        .into_iter()
        .find(|account| account.username == "bob")
        .expect("bob");
    assert!(account.projects.is_empty());
    test.stop().await;
}

#[tokio::test]
async fn machine_token_authenticates_api_and_mcp_from_headers_only() {
    let (app, router, name) = required_app("alice").await;
    let issued = app
        .state
        .accounts
        .create_user_token(&test_authority(), &user(&name), "agent")
        .await
        .unwrap();

    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(issued.token.expose()),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let bearer = format!("Bearer {}", issued.token.expose());
    let (status, _, _) = call_with_headers(
        &router,
        Method::POST,
        "/api/tasks_list",
        &[("Authorization", &bearer)],
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let lowercase = format!("bearer {}", issued.token.expose());
    let (status, _, _) = call_with_headers(
        &router,
        Method::POST,
        "/api/tasks_list",
        &[("Authorization", &lowercase)],
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        None,
        Some(issued.token.expose()),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _, _) = call(
        &router,
        Method::POST,
        "/mcp",
        Some(issued.token.expose()),
        None,
        "{}",
    )
    .await;
    assert_ne!(status, StatusCode::UNAUTHORIZED);

    let (status, headers, _) = call(&router, Method::POST, "/mcp", None, None, "{}").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        headers
            .get(header::WWW_AUTHENTICATE)
            .and_then(|value| value.to_str().ok()),
        Some(
            "Bearer resource_metadata=\"http://127.0.0.1:45883/.well-known/oauth-protected-resource/mcp\", scope=\"mcp\""
        )
    );

    let session = sign_in_token(&router, "alice").await;
    let session_bearer = format!("Bearer {session}");
    let (status, _, _) = call_with_headers(
        &router,
        Method::POST,
        "/api/tasks_list",
        &[("Authorization", &session_bearer)],
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    app.stop().await;
}

#[tokio::test]
async fn machine_token_issued_in_another_store_works_and_revoke_blocks_it() {
    let (app, router, name) = required_app("alice").await;
    let external = AuthRuntime::open(
        &app.state.config,
        Arc::new(crate::accounts::DatabaseProjects::new(app.state.db.clone())),
    )
    .await
    .unwrap();
    let external_accounts = external.accounts();
    let issued = external_accounts
        .create_user_token(&test_authority(), &user(&name), "cli agent")
        .await
        .unwrap();

    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(issued.token.expose()),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let listed = app
        .state
        .accounts
        .list_user_tokens(&test_authority(), &user(&name))
        .await
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, issued.id);

    external_accounts
        .revoke_user_token(&test_authority(), &issued.id)
        .await
        .unwrap();
    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(issued.token.expose()),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    external.close().await;
    app.stop().await;
}

#[tokio::test]
async fn password_reset_in_another_store_revokes_machine_tokens() {
    let (app, router, name) = required_app("alice").await;
    let issued = app
        .state
        .accounts
        .create_user_token(&test_authority(), &user(&name), "agent")
        .await
        .unwrap();
    let external = AuthRuntime::open(
        &app.state.config,
        Arc::new(crate::accounts::DatabaseProjects::new(app.state.db.clone())),
    )
    .await
    .unwrap();
    external
        .accounts()
        .reset_password(
            &test_authority(),
            &user(&name),
            Password::new("another correct horse"),
        )
        .await
        .unwrap();

    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(issued.token.expose()),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    external.close().await;
    app.stop().await;
}

#[tokio::test]
async fn logout_and_login_do_not_revoke_a_machine_token() {
    let (app, router, name) = required_app("alice").await;
    let issued = app
        .state
        .accounts
        .create_user_token(&test_authority(), &user(&name), "agent")
        .await
        .unwrap();

    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/auth/logout",
        Some(issued.token.expose()),
        None,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/auth/login",
        Some(issued.token.expose()),
        None,
        &login_body("alice"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = call(
        &router,
        Method::POST,
        "/api/tasks_list",
        Some(issued.token.expose()),
        None,
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    app.stop().await;
}

#[tokio::test]
async fn machine_token_rights_follow_project_grants() {
    let (test, router, _) = required_app("root").await;
    let root_token = sign_in_token(&router, "root").await;
    let (status, project) = post_json_token(
        &router,
        &root_token,
        "/api/projects_create",
        serde_json::json!({"name": "Alpha", "prefix": "ALP"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let project_id = project["id"].as_str().unwrap().to_owned();
    test.state
        .accounts
        .create_user(
            &test_authority(),
            &user("bob"),
            Password::new(PASSWORD),
            xboct_log_core::InstanceRole::Member,
        )
        .await
        .unwrap();
    grant_project_role(&test, "bob", &project_id, xboct_log_core::ProjectRole::Read).await;
    let issued = test
        .state
        .accounts
        .create_user_token(&test_authority(), &user("bob"), "agent")
        .await
        .unwrap();
    let body = serde_json::json!({"project_id": project_id, "title": "Agent task"});
    let (status, _) = post_json_token(
        &router,
        issued.token.expose(),
        "/api/tasks_create",
        body.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    grant_project_role(
        &test,
        "bob",
        &project_id,
        xboct_log_core::ProjectRole::Write,
    )
    .await;
    let (status, task) =
        post_json_token(&router, issued.token.expose(), "/api/tasks_create", body).await;
    assert_eq!(status, StatusCode::OK);
    let task_id = task["id"].as_str().unwrap().to_owned();

    test.state
        .accounts
        .remove_project_grant(
            &test_authority(),
            &user("bob"),
            &ProjectId::new(&project_id),
        )
        .await
        .unwrap();
    let (status, _) = post_json_token(
        &router,
        issued.token.expose(),
        "/api/tasks_get",
        serde_json::json!({"task_id": task_id}),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    test.stop().await;
}
