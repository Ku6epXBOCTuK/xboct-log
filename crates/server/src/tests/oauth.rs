use std::sync::Arc;

use super::*;
use crate::accounts::test_authority;
use crate::auth::Password;
use crate::oauth::{ClientMetadata, ClientMetadataResolver, OAuthRuntime, PublicOrigin};
use async_trait::async_trait;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;
use url::Url;
use xboct_log_core::InstanceRole;

const PASSWORD: &str = "correct horse battery";
const ORIGIN: &str = "http://127.0.0.1:45883";
const REDIRECT_URI: &str = "http://127.0.0.1:9999/callback";
const VERIFIER: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

async fn app_with_user(name: &str) -> TestApp {
    let app = test_migrated_app().await;
    app.state
        .accounts
        .create_user(
            &test_authority(),
            &crate::auth::Username::parse(name).unwrap(),
            Password::new(PASSWORD),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    app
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

async fn get(router: &Router, uri: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
    send(router, Method::GET, uri, &[], "").await
}

fn location(headers: &HeaderMap) -> String {
    headers
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .expect("missing Location header")
        .to_owned()
}

fn form_body(pairs: &[(&str, &str)]) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (name, value) in pairs {
        serializer.append_pair(name, value);
    }
    serializer.finish()
}

async fn sign_in_cookie(router: &Router, name: &str) -> String {
    let (status, headers, _) = send(
        router,
        Method::POST,
        "/api/auth/login",
        &[("content-type", "application/json")],
        &json!({ "username": name, "password": PASSWORD }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .expect("missing session cookie");
    cookie.split(';').next().unwrap().to_owned()
}

async fn register_client(router: &Router, name: &str) -> Value {
    let (status, _, body) = send(
        router,
        Method::POST,
        "/oauth/register",
        &[("content-type", "application/json")],
        &json!({
            "client_name": name,
            "redirect_uris": [REDIRECT_URI],
            "token_endpoint_auth_method": "none",
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
        })
        .to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    serde_json::from_slice(&body).unwrap()
}

fn authorize_uri(client_id: &str, redirect_uri: &str, state: &str, challenge: &str) -> String {
    let mut url = Url::parse(&format!("{ORIGIN}/oauth/authorize")).unwrap();
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("scope", "mcp")
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("resource", &format!("{ORIGIN}/mcp"));
    format!("{}?{}", url.path(), url.query().unwrap())
}

async fn begin_consent(router: &Router, cookie: &str, client_id: &str, state: &str) -> String {
    let uri = authorize_uri(client_id, REDIRECT_URI, state, &challenge(VERIFIER));
    let (status, headers, _) = send(router, Method::GET, &uri, &[("cookie", cookie)], "").await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let target = location(&headers);
    let target = Url::parse(&format!("{ORIGIN}{target}")).unwrap();
    target
        .query_pairs()
        .find(|(name, _)| name == "request_id")
        .map(|(_, value)| value.into_owned())
        .expect("missing request_id")
}

async fn decide(router: &Router, cookie: &str, request_id: &str, allow: bool) -> String {
    let (status, _, body) = send(
        router,
        Method::POST,
        "/api/auth/oauth_decision",
        &[
            ("content-type", "application/json"),
            ("cookie", cookie),
            ("origin", ORIGIN),
        ],
        &json!({ "requestId": request_id, "allow": allow }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    value["redirectTo"].as_str().unwrap().to_owned()
}

fn query_value(url: &str, name: &str) -> Option<String> {
    Url::parse(url)
        .ok()?
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

async fn token_request(router: &Router, pairs: &[(&str, &str)]) -> (StatusCode, HeaderMap, Value) {
    let (status, headers, body) = send(
        router,
        Method::POST,
        "/oauth/token",
        &[("content-type", "application/x-www-form-urlencoded")],
        &form_body(pairs),
    )
    .await;
    let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, headers, value)
}

struct ConsentResult {
    client_id: String,
    code: String,
}

async fn authorize_and_consent(router: &Router, client_name: &str) -> ConsentResult {
    let client = register_client(router, client_name).await;
    let client_id = client["client_id"].as_str().unwrap().to_owned();
    let cookie = sign_in_cookie(router, "alice").await;
    let request_id = begin_consent(router, &cookie, &client_id, "state-1").await;
    let redirect = decide(router, &cookie, &request_id, true).await;
    let code = query_value(&redirect, "code").expect("missing code");
    ConsentResult { client_id, code }
}

async fn exchange_code(router: &Router, consent: &ConsentResult) -> Value {
    let (status, headers, body) = token_request(
        router,
        &[
            ("grant_type", "authorization_code"),
            ("code", &consent.code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", &consent.client_id),
            ("code_verifier", VERIFIER),
            ("resource", &format!("{ORIGIN}/mcp")),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        headers
            .get(header::CACHE_CONTROL)
            .and_then(|value| value.to_str().ok()),
        Some("no-store")
    );
    body
}

async fn mcp_initialize(
    router: &Router,
    access_token: Option<&str>,
    extra: &[(&str, &str)],
) -> (StatusCode, HeaderMap) {
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "oauth-test", "version": "1" }
        }
    })
    .to_string();
    let authorization = access_token.map(|token| format!("Bearer {token}"));
    let mut headers = vec![
        ("host", "127.0.0.1:45883"),
        ("content-type", "application/json"),
        ("accept", "application/json, text/event-stream"),
    ];
    if let Some(authorization) = authorization.as_deref() {
        headers.push(("authorization", authorization));
    }
    headers.extend_from_slice(extra);
    let (status, headers, _) = send(router, Method::POST, "/mcp", &headers, &body).await;
    (status, headers)
}

#[tokio::test]
async fn discovery_describes_the_server_and_requires_auth_mode() {
    let local = test_migrated_app().await;
    let (status, _, _) = get(&local.router, "/.well-known/oauth-protected-resource/mcp").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    local.stop().await;

    let app = app_with_user("alice").await;
    let (status, _, body) = get(&app.router, "/.well-known/oauth-protected-resource/mcp").await;
    assert_eq!(status, StatusCode::OK);
    let metadata: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(metadata["resource"], format!("{ORIGIN}/mcp"));
    assert_eq!(metadata["authorization_servers"], json!([ORIGIN]));
    assert_eq!(metadata["scopes_supported"], json!(["mcp"]));

    let (status, _, body) = get(&app.router, "/.well-known/oauth-authorization-server").await;
    assert_eq!(status, StatusCode::OK);
    let server: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(server["issuer"], ORIGIN);
    assert_eq!(
        server["authorization_endpoint"],
        format!("{ORIGIN}/oauth/authorize")
    );
    assert_eq!(server["token_endpoint"], format!("{ORIGIN}/oauth/token"));
    assert_eq!(server["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(server["client_id_metadata_document_supported"], true);
    assert_eq!(
        server["authorization_response_iss_parameter_supported"],
        true
    );
    app.stop().await;
}

#[tokio::test]
async fn authorization_code_flow_grants_scoped_mcp_access_and_can_be_revoked() {
    let app = app_with_user("alice").await;
    let client = register_client(&app.router, "Test Browser").await;
    let client_id = client["client_id"].as_str().unwrap().to_owned();
    assert_eq!(client["token_endpoint_auth_method"], "none");

    let uri = authorize_uri(&client_id, REDIRECT_URI, "state-1", &challenge(VERIFIER));
    let (status, headers, _) = get(&app.router, &uri).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let login = location(&headers);
    assert!(login.starts_with("/login?next="), "{login}");

    let cookie = sign_in_cookie(&app.router, "alice").await;
    let request_id = begin_consent(&app.router, &cookie, &client_id, "state-1").await;
    let (status, _, body) = send(
        &app.router,
        Method::POST,
        "/api/auth/oauth_consent",
        &[
            ("content-type", "application/json"),
            ("cookie", &cookie),
            ("origin", ORIGIN),
        ],
        &json!({ "requestId": request_id }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let preview: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(preview["clientName"], "Test Browser");
    assert_eq!(preview["scope"], "mcp");
    assert_eq!(preview["resource"], format!("{ORIGIN}/mcp"));

    let denied_id = {
        let uri = authorize_uri(&client_id, REDIRECT_URI, "state-deny", &challenge(VERIFIER));
        let (status, headers, _) =
            send(&app.router, Method::GET, &uri, &[("cookie", &cookie)], "").await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let target = Url::parse(&format!("{ORIGIN}{}", location(&headers))).unwrap();
        target
            .query_pairs()
            .find(|(name, _)| name == "request_id")
            .unwrap()
            .1
            .into_owned()
    };
    let denied = decide(&app.router, &cookie, &denied_id, false).await;
    assert_eq!(
        query_value(&denied, "error").as_deref(),
        Some("access_denied")
    );
    assert_eq!(query_value(&denied, "state").as_deref(), Some("state-deny"));
    assert_eq!(query_value(&denied, "iss").as_deref(), Some(ORIGIN));

    let redirect = decide(&app.router, &cookie, &request_id, true).await;
    assert_eq!(query_value(&redirect, "state").as_deref(), Some("state-1"));
    assert_eq!(query_value(&redirect, "iss").as_deref(), Some(ORIGIN));
    let code = query_value(&redirect, "code").expect("missing code");

    let (status, _, mismatch) = token_request(
        &app.router,
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT_URI),
            ("client_id", &client_id),
            ("code_verifier", VERIFIER),
            ("resource", "http://127.0.0.1:45883/other"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(mismatch["error"], "invalid_target");

    let consent = ConsentResult {
        client_id: client_id.clone(),
        code,
    };
    let tokens = exchange_code(&app.router, &consent).await;
    assert_eq!(tokens["token_type"], "Bearer");
    assert_eq!(tokens["scope"], "mcp");
    let access = tokens["access_token"].as_str().unwrap().to_owned();
    let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();

    let (status, headers) = mcp_initialize(&app.router, Some(&access), &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.get("mcp-session-id").is_some());

    let (status, _) = mcp_initialize(&app.router, None, &[("cookie", &cookie)]).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = mcp_initialize(
        &app.router,
        None,
        &[("cookie", &cookie), ("origin", "https://evil.example")],
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _, _) = send(
        &app.router,
        Method::POST,
        "/api/tasks_list",
        &[
            ("content-type", "application/json"),
            ("authorization", &format!("Bearer {access}")),
        ],
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _, body) = send(
        &app.router,
        Method::POST,
        "/api/auth/oauth_grants",
        &[
            ("content-type", "application/json"),
            ("cookie", &cookie),
            ("origin", ORIGIN),
        ],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let grants: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(grants["apps"][0]["clientName"], "Test Browser");
    assert_eq!(grants["apps"][0]["authorizations"], 1);

    let (status, _, _) = send(
        &app.router,
        Method::POST,
        "/api/auth/oauth_grants_revoke",
        &[
            ("content-type", "application/json"),
            ("cookie", &cookie),
            ("origin", ORIGIN),
        ],
        &json!({ "clientId": client_id }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, headers) = mcp_initialize(&app.router, Some(&access), &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(
        headers
            .get(header::WWW_AUTHENTICATE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("error=\"invalid_token\""))
    );
    let (status, _, refreshed) = token_request(
        &app.router,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh),
            ("client_id", &client_id),
            ("resource", &format!("{ORIGIN}/mcp")),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(refreshed["error"], "invalid_grant");
    app.stop().await;
}

#[tokio::test]
async fn refresh_rotation_detects_reuse_and_password_reset_revokes_tokens() {
    let app = app_with_user("alice").await;
    let consent = authorize_and_consent(&app.router, "Rotation Client").await;
    let tokens = exchange_code(&app.router, &consent).await;
    let old_refresh = tokens["refresh_token"].as_str().unwrap().to_owned();

    let (status, _, rotated) = token_request(
        &app.router,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &old_refresh),
            ("client_id", &consent.client_id),
            ("resource", &format!("{ORIGIN}/mcp")),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let new_access = rotated["access_token"].as_str().unwrap().to_owned();
    let new_refresh = rotated["refresh_token"].as_str().unwrap().to_owned();
    assert_ne!(old_refresh, new_refresh);
    let (status, _) = mcp_initialize(&app.router, Some(&new_access), &[]).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, replay) = token_request(
        &app.router,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &old_refresh),
            ("client_id", &consent.client_id),
            ("resource", &format!("{ORIGIN}/mcp")),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(replay["error"], "invalid_grant");
    let (status, _) = mcp_initialize(&app.router, Some(&new_access), &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, after_reuse) = token_request(
        &app.router,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &new_refresh),
            ("client_id", &consent.client_id),
            ("resource", &format!("{ORIGIN}/mcp")),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(after_reuse["error"], "invalid_grant");

    let second = authorize_and_consent(&app.router, "Reset Client").await;
    let second_tokens = exchange_code(&app.router, &second).await;
    let access = second_tokens["access_token"].as_str().unwrap().to_owned();
    let refresh = second_tokens["refresh_token"].as_str().unwrap().to_owned();
    app.state
        .accounts
        .reset_password(
            &test_authority(),
            &crate::auth::Username::parse("alice").unwrap(),
            Password::new("a new password"),
        )
        .await
        .unwrap();
    let (status, _) = mcp_initialize(&app.router, Some(&access), &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _, reset) = token_request(
        &app.router,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh),
            ("client_id", &second.client_id),
            ("resource", &format!("{ORIGIN}/mcp")),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(reset["error"], "invalid_grant");
    app.stop().await;
}

struct FakeMetadataResolver {
    expected_client_id: String,
}

#[async_trait]
impl ClientMetadataResolver for FakeMetadataResolver {
    async fn resolve(&self, client_id_url: &str) -> Result<ClientMetadata, String> {
        if client_id_url != self.expected_client_id {
            return Err("unknown client".to_owned());
        }
        Ok(ClientMetadata {
            client_id: client_id_url.to_owned(),
            client_name: "Metadata Client".to_owned(),
            redirect_uris: vec![REDIRECT_URI.to_owned()],
        })
    }
}

#[tokio::test]
async fn client_metadata_document_identifies_the_client() {
    let app = app_with_user("alice").await;
    let client_id = "https://client.example/oauth/client.json";
    let mut state = app.state.clone();
    state.oauth = OAuthRuntime::new(
        PublicOrigin::parse(ORIGIN).unwrap(),
        Arc::new(FakeMetadataResolver {
            expected_client_id: client_id.to_owned(),
        }),
    );
    let router = crate::app(state, true);
    let cookie = sign_in_cookie(&router, "alice").await;
    let request_id = begin_consent(&router, &cookie, client_id, "state-cimd").await;
    let (status, _, body) = send(
        &router,
        Method::POST,
        "/api/auth/oauth_consent",
        &[
            ("content-type", "application/json"),
            ("cookie", &cookie),
            ("origin", ORIGIN),
        ],
        &json!({ "requestId": request_id }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let preview: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(preview["clientName"], "Metadata Client");
    let redirect = decide(&router, &cookie, &request_id, true).await;
    let code = query_value(&redirect, "code").unwrap();
    let tokens = exchange_code(
        &router,
        &ConsentResult {
            client_id: client_id.to_owned(),
            code,
        },
    )
    .await;
    let (status, _) = mcp_initialize(&router, tokens["access_token"].as_str(), &[]).await;
    assert_eq!(status, StatusCode::OK);
    app.stop().await;
}
