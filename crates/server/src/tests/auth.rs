use std::net::SocketAddr;

use axum::extract::ConnectInfo;
use axum::http::HeaderValue;

use super::*;
use crate::auth::{AuthStore, COOKIE_NAME, TOKEN_HEADER};
use crate::routes::{is_loopback_host, login_source};

const PASSWORD: &str = "correct horse battery";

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

async fn required_app(name: &str) -> (TestApp, Router, String) {
    let test = test_migrated_app().await;
    let actor = test.state.auth.create_user(name, PASSWORD).await.unwrap();
    let router = crate::app(test.state.clone(), true);
    (test, router, actor.name)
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
    app.state.auth.create_user("bob", PASSWORD).await.unwrap();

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
async fn remote_login_sets_a_secure_cookie() {
    let (_app, router, _) = required_app("eve").await;
    let builder = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::HOST, "tracker.example:45883")
        .extension(ConnectInfo::<SocketAddr>(PEER.parse().unwrap()));
    let response = router
        .clone()
        .oneshot(builder.body(Body::from(login_body("eve"))).unwrap())
        .await
        .unwrap();
    let cookie = header(response.headers(), "set-cookie");
    assert!(cookie.contains("Secure"), "{cookie}");
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn adding_a_user_switches_mode_without_restart() {
    let app = test_migrated_app().await;
    let path = app.state.config.auth_db_path();
    let external = AuthStore::open(&path, &app.state.config).await.unwrap();
    external.create_user("alice", PASSWORD).await.unwrap();

    let (status, _, _) = app.post_json("/api/tasks_list", "{}", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, body) = app.get("/api/auth/state").await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(value["mode"], "required");
    assert_eq!(value["session"], Value::Null);

    external.close().await;
    app.stop().await;
}

#[tokio::test]
async fn a_fresh_data_folder_starts_in_local_mode() {
    let app = test_migrated_app().await;
    assert_eq!(app.state.auth.mode().await.unwrap(), AuthMode::Local);
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, HeaderValue::from_static("127.0.0.1:45883"));
    assert!(is_loopback_host(&headers));
    headers.insert(header::HOST, HeaderValue::from_static("0.0.0.0:45883"));
    assert!(!is_loopback_host(&headers));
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
        "192.0.2.20:41000",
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

    app.state.auth.clear_login_attempts("alice").await.unwrap();
    assert_eq!(sign_in(&router, "alice", PASSWORD).await.0, StatusCode::OK);
    app.stop().await;
}

#[test]
fn forwarded_source_is_trusted_only_from_a_loopback_peer() {
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-forwarded-for",
        HeaderValue::from_static("203.0.113.5, 192.0.2.1"),
    );
    let loopback: SocketAddr = PEER.parse().unwrap();
    let remote: SocketAddr = "192.0.2.20:41000".parse().unwrap();
    assert_eq!(login_source(&loopback, &headers).to_string(), "192.0.2.1");
    assert_eq!(login_source(&remote, &headers), remote.ip());
    assert_eq!(login_source(&loopback, &HeaderMap::new()), loopback.ip());
}
