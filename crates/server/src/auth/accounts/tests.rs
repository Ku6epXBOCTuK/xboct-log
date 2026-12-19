use std::ops::Deref;
use std::path::Path;
use std::sync::Arc;

use crate::auth::{
    ApiCredential, AuthOutcome, AuthRuntime, AuthService, Credential, LoginAttempt, Password,
    Username, hex_digest, now_secs,
};
use async_trait::async_trait;
use xboct_log_core::{AppErrorKind, Config, DataDir, Db, InstanceRole, ProjectId, ProjectRole};
use xboct_log_test_support::scratch_dir;

use super::*;

struct AnyProjects;

#[async_trait]
impl ProjectCatalog for AnyProjects {
    async fn contains(&self, _project_id: &ProjectId) -> Result<bool> {
        Ok(true)
    }
}

struct TestStore {
    auth: Arc<AuthService>,
    accounts: Arc<AccountService>,
    db: Db,
}

impl TestStore {
    async fn open(path: impl AsRef<Path>, config: &Config) -> Self {
        let path = path.as_ref();
        let mut runtime_config = config.clone();
        runtime_config.data = DataDir::new(path.parent().unwrap()).unwrap();
        let runtime = AuthRuntime::open(&runtime_config, Arc::new(AnyProjects))
            .await
            .unwrap();
        let db = Db::open(path).await.unwrap();
        Self {
            auth: runtime.auth(),
            accounts: runtime.accounts(),
            db,
        }
    }

    async fn open_named(name: &str, config: &Config) -> Self {
        Self::open(scratch_dir(name).join("auth.db"), config).await
    }

    fn accounts(&self) -> Arc<AccountService> {
        self.accounts.clone()
    }

    fn db(&self) -> &Db {
        &self.db
    }

    async fn close(&self) {
        self.db.pool().close().await;
        self.auth.close().await;
    }
}

impl Deref for TestStore {
    type Target = AuthService;

    fn deref(&self) -> &Self::Target {
        &self.auth
    }
}

fn user(name: &str) -> Username {
    Username::parse(name).unwrap()
}

fn project(name: &str) -> ProjectId {
    ProjectId::new(name)
}

fn test_config(ttl_secs: i64) -> Config {
    let mut config = Config::from_lookup(DataDir::new(".").unwrap(), |_| None).unwrap();
    config.session_ttl_secs = ttl_secs;
    config
}

async fn store_with_config(name: &str, config: &Config) -> TestStore {
    TestStore::open_named(name, config).await
}

async fn store() -> TestStore {
    store_with_config("accounts", &test_config(3600)).await
}

fn service(store: &TestStore) -> Arc<AccountService> {
    store.accounts()
}

fn attempt(username: &str, password: &str) -> LoginAttempt {
    LoginAttempt {
        source: "127.0.0.1".parse().unwrap(),
        username: username.to_owned(),
        password: Password::new(password),
    }
}

fn session_credential(token: &str) -> Credential {
    Credential::TokenHeader(token.to_owned())
}

fn machine_credential(token: &str) -> Credential {
    Credential::Bearer(token.to_owned())
}

async fn session_for(auth: &AuthService, token: &str) -> AuthenticatedSession {
    match auth
        .resolve_credential(&session_credential(token))
        .await
        .unwrap()
        .unwrap()
    {
        ApiCredential::Session(session) => session,
        ApiCredential::MachineToken(_) => panic!("session resolved as a machine token"),
    }
}

async fn insert_oauth_state(auth: &TestStore, user_id: &UserId) {
    let now = now_secs();
    let hash = format!("oauth-hash-{user_id}");
    sqlx::query("DELETE FROM oauth_grants WHERE id = ?")
        .bind(format!("grant-{user_id}"))
        .execute(auth.db().pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO oauth_grants (
             id, user_id, client_id, client_name, scope, resource, created_at, last_used_at
         ) VALUES (?, ?, 'client-1', 'Test App', 'mcp', 'http://127.0.0.1:45883/mcp', ?, ?)",
    )
    .bind(format!("grant-{user_id}"))
    .bind(user_id)
    .bind(now)
    .bind(now)
    .execute(auth.db().pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO oauth_tokens (
             token_hash, grant_id, user_id, client_id, kind, scope, resource,
             created_at, expires_at
         ) VALUES (?, ?, ?, 'client-1', 'access', 'mcp', 'http://127.0.0.1:45883/mcp', ?, ?)",
    )
    .bind(&hash)
    .bind(format!("grant-{user_id}"))
    .bind(user_id)
    .bind(now)
    .bind(now + 3600)
    .execute(auth.db().pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO oauth_codes (
             code_hash, user_id, client_id, client_name, redirect_uri, scope, resource,
             code_challenge, expires_at
         ) VALUES (?, ?, 'client-1', 'Test App', 'http://127.0.0.1:9999/callback',
                   'mcp', 'http://127.0.0.1:45883/mcp', 'challenge', ?)",
    )
    .bind(format!("code-{user_id}"))
    .bind(user_id)
    .bind(now + 60)
    .execute(auth.db().pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO oauth_requests (
             id, user_id, client_id, client_name, redirect_uri, scope, resource,
             code_challenge, code_challenge_method, created_at, expires_at
         ) VALUES (?, ?, 'client-1', 'Test App', 'http://127.0.0.1:9999/callback',
                   'mcp', 'http://127.0.0.1:45883/mcp', 'challenge', 'S256', ?, ?)",
    )
    .bind(format!("request-{user_id}"))
    .bind(user_id)
    .bind(now)
    .bind(now + 600)
    .execute(auth.db().pool())
    .await
    .unwrap();
}

async fn oauth_state_is_revoked(auth: &TestStore, user_id: &UserId) -> bool {
    let revoked: Option<i64> =
        sqlx::query_scalar("SELECT revoked_at FROM oauth_grants WHERE id = ?")
            .bind(format!("grant-{user_id}"))
            .fetch_optional(auth.db().pool())
            .await
            .unwrap()
            .flatten();
    let tokens: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM oauth_tokens WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(auth.db().pool())
        .await
        .unwrap();
    let codes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM oauth_codes WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(auth.db().pool())
        .await
        .unwrap();
    let requests: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM oauth_requests WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(auth.db().pool())
        .await
        .unwrap();
    revoked.is_some() && tokens == 0 && codes == 0 && requests == 0
}

#[tokio::test]
async fn create_user_stores_an_explicit_role_and_hashes_the_password() {
    let store = store().await;
    let accounts = service(&store);
    let actor = accounts
        .create_user(
            &test_authority(),
            &user("Alice"),
            Password::new("correct horse battery"),
            InstanceRole::Member,
        )
        .await
        .unwrap();
    assert_eq!(actor.name, "Alice");

    let listed = accounts.list_accounts(&test_authority()).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].username, "Alice");
    assert_eq!(listed[0].role, InstanceRole::Member);

    let hashes: Vec<String> = sqlx::query_scalar("SELECT password_hash FROM users")
        .fetch_all(store.db().pool())
        .await
        .unwrap();
    assert!(hashes[0].starts_with("$argon2id$"));
    assert!(!hashes[0].contains("correct horse battery"));

    assert_eq!(store.mode().await.unwrap(), crate::auth::AuthMode::Required);
    assert_eq!(
        store
            .authenticate(attempt("alice", "correct horse battery"))
            .await
            .unwrap(),
        AuthOutcome::Authenticated(actor)
    );
    assert_eq!(
        store
            .authenticate(attempt("alice", "wrong password"))
            .await
            .unwrap(),
        AuthOutcome::Rejected
    );
    let error = accounts
        .create_user(
            &test_authority(),
            &user("ALICE"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Conflict);
    assert_eq!(error.message(), "user already exists: ALICE");
    store.close().await;
}

#[tokio::test]
async fn sessions_expose_public_ids_without_secrets() {
    let store = store().await;
    let accounts = service(&store);
    let actor = accounts
        .create_user(
            &test_authority(),
            &user("alice"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    let issued = store.create_session(&actor).await.unwrap();
    assert_eq!(issued.session.id.as_str().len(), TOKEN_BYTES * 2);
    assert_ne!(issued.session.id.as_str(), issued.token);
    assert!(
        issued
            .session
            .id
            .as_str()
            .chars()
            .all(|c| c.is_ascii_hexdigit())
    );

    let stored: Vec<(String, String)> = sqlx::query_as("SELECT id, token_hash FROM auth_sessions")
        .fetch_all(store.db().pool())
        .await
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].0, issued.session.id.as_str());
    assert_eq!(stored[0].1, hex_digest(issued.token.as_bytes()));
    assert_ne!(stored[0].1, issued.token);

    let listed = accounts
        .list_sessions(&test_authority(), &user("ALICE"))
        .await
        .unwrap();
    assert_eq!(listed, vec![issued.session.clone()]);
    let value = serde_json::to_value(&listed[0]).unwrap();
    let map = value.as_object().unwrap();
    assert_eq!(map.len(), 3);
    assert_eq!(map["id"], issued.session.id.as_str());
    assert!(map.contains_key("created_at"));
    assert!(map.contains_key("expires_at"));
    assert!(!value.to_string().contains(&issued.token));
    assert!(!value.to_string().contains(&stored[0].1));

    let credential = store
        .resolve_credential(&session_credential(&issued.token))
        .await
        .unwrap()
        .unwrap();
    match credential {
        ApiCredential::Session(session) => {
            assert_eq!(session.id(), &issued.session.id);
            assert_eq!(session.principal().actor(), &actor);
        }
        ApiCredential::MachineToken(_) => panic!("session token resolved as a machine token"),
    }

    accounts
        .revoke_session(&test_authority(), &issued.session.id)
        .await
        .unwrap();
    assert!(
        accounts
            .list_sessions(&test_authority(), &user("alice"))
            .await
            .unwrap()
            .is_empty()
    );
    let error = accounts
        .revoke_session(&test_authority(), &issued.session.id)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::NotFound);
    let error = accounts
        .list_sessions(&test_authority(), &user("missing"))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::NotFound);
    store.close().await;
}

#[tokio::test]
async fn migration_assigns_public_ids_to_existing_sessions() {
    let dir = scratch_dir("accounts-session-migration");
    let path = dir.join("auth.db");
    let config = test_config(3600);
    let store = TestStore::open(&path, &config).await;
    let actor = service(&store)
        .create_user(
            &test_authority(),
            &user("alice"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    sqlx::query("DROP TABLE auth_sessions")
        .execute(store.db().pool())
        .await
        .unwrap();
    sqlx::query(
        "CREATE TABLE auth_sessions (
            token_hash TEXT PRIMARY KEY,
            user_id TEXT NOT NULL,
            username TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            expires_at INTEGER NOT NULL,
            FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
        )",
    )
    .execute(store.db().pool())
    .await
    .unwrap();
    sqlx::query("CREATE INDEX idx_auth_sessions_user ON auth_sessions(user_id)")
        .execute(store.db().pool())
        .await
        .unwrap();
    let now = now_secs();
    let mut tokens = Vec::new();
    for offset in 0..2 {
        let token = crate::auth::random_hex(TOKEN_BYTES).unwrap();
        sqlx::query(
            "INSERT INTO auth_sessions (token_hash, user_id, username, created_at, expires_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(hex_digest(token.as_bytes()))
        .bind(&actor.id)
        .bind(&actor.name)
        .bind(now + offset)
        .bind(now + 3600)
        .execute(store.db().pool())
        .await
        .unwrap();
        tokens.push(token);
    }
    sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 7")
        .execute(store.db().pool())
        .await
        .unwrap();
    sqlx::query("UPDATE users SET username = 'Alicia' WHERE id = ?")
        .bind(&actor.id)
        .execute(store.db().pool())
        .await
        .unwrap();
    store.close().await;

    let reopened = TestStore::open(&path, &config).await;
    let reopened_accounts = service(&reopened);
    let columns: Vec<String> =
        sqlx::query_scalar("SELECT name FROM pragma_table_info('auth_sessions')")
            .fetch_all(reopened.db().pool())
            .await
            .unwrap();
    assert!(columns.iter().any(|name| name == "id"));
    assert!(!columns.iter().any(|name| name == "username"));
    let index: Option<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name = 'idx_auth_sessions_user'",
    )
    .fetch_optional(reopened.db().pool())
    .await
    .unwrap();
    assert_eq!(index.as_deref(), Some("idx_auth_sessions_user"));

    let mut ids = Vec::new();
    for token in &tokens {
        let credential = reopened
            .resolve_credential(&session_credential(token))
            .await
            .unwrap()
            .unwrap();
        match credential {
            ApiCredential::Session(session) => {
                assert_eq!(session.principal().actor().name, "Alicia");
                ids.push(session.id().clone());
            }
            ApiCredential::MachineToken(_) => {
                panic!("preserved session token resolved as a machine token")
            }
        }
    }
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    assert!(ids.iter().all(|id| id.as_str().len() == TOKEN_BYTES * 2));
    let listed = reopened_accounts
        .list_sessions(&test_authority(), &user("Alicia"))
        .await
        .unwrap();
    assert_eq!(listed.len(), 2);
    reopened.close().await;
}

#[tokio::test]
async fn oauth_tables_reject_unknown_user_ids() {
    let store = store().await;
    let inserts = [
        "INSERT INTO oauth_requests (id, user_id, client_id, client_name, redirect_uri, scope, resource, code_challenge, code_challenge_method, created_at, expires_at)
         VALUES ('request-1', 'unknown-user', 'client-1', 'Client', 'http://localhost/cb', 'mcp', 'http://localhost/mcp', 'challenge', 'S256', 0, 9999999999)",
        "INSERT INTO oauth_grants (id, user_id, client_id, client_name, scope, resource, created_at, last_used_at)
         VALUES ('grant-1', 'unknown-user', 'client-1', 'Client', 'mcp', 'http://localhost/mcp', 0, 0)",
        "INSERT INTO oauth_codes (code_hash, user_id, client_id, client_name, redirect_uri, scope, resource, code_challenge, expires_at)
         VALUES ('code-1', 'unknown-user', 'client-1', 'Client', 'http://localhost/cb', 'mcp', 'http://localhost/mcp', 'challenge', 9999999999)",
        "INSERT INTO oauth_tokens (token_hash, grant_id, user_id, client_id, kind, scope, resource, created_at, expires_at)
         VALUES ('token-1', 'grant-1', 'unknown-user', 'client-1', 'access', 'mcp', 'http://localhost/mcp', 0, 9999999999)",
    ];
    for statement in inserts {
        let result = sqlx::query(statement).execute(store.db().pool()).await;
        assert!(
            result.is_err(),
            "statement unexpectedly succeeded: {statement}"
        );
    }
    store.close().await;
}

#[tokio::test]
async fn account_views_never_expose_password_hashes_or_token_secrets() {
    let store = store().await;
    let accounts = service(&store);
    let actor = accounts
        .create_user(
            &test_authority(),
            &user("alice"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    let issued = accounts
        .create_user_token(&test_authority(), &user("alice"), "agent")
        .await
        .unwrap();
    let secret = issued.token.expose().to_owned();
    let session = store.create_session(&actor).await.unwrap();
    insert_oauth_state(&store, &actor.id).await;

    let password_hash: String = sqlx::query_scalar("SELECT password_hash FROM users")
        .fetch_one(store.db().pool())
        .await
        .unwrap();
    let token_hash: String = sqlx::query_scalar("SELECT token_hash FROM user_tokens")
        .fetch_one(store.db().pool())
        .await
        .unwrap();

    let details = accounts
        .account(&test_authority(), &user("alice"))
        .await
        .unwrap();
    assert_eq!(details.sessions, vec![session.session.clone()]);
    assert_eq!(details.tokens.len(), 1);
    assert_eq!(details.apps.len(), 1);
    let serialized = serde_json::to_string(&details).unwrap();
    for secret in [
        "correct horse battery",
        password_hash.as_str(),
        secret.as_str(),
        token_hash.as_str(),
        "oauth-hash",
    ] {
        assert!(!serialized.contains(secret), "leaked {secret}");
    }

    let debug_password = format!("{:?}", Password::new("correct horse battery"));
    assert!(!debug_password.contains("correct horse battery"));
    let debug_token = format!("{issued:?}");
    assert!(!debug_token.contains(&secret));
    let debug_session = format!("{session:?}");
    assert!(!debug_session.contains(&session.token));

    let listed = accounts.list_accounts(&test_authority()).await.unwrap();
    let serialized = serde_json::to_string(&listed).unwrap();
    assert!(!serialized.contains("password"));
    assert!(!serialized.contains(&secret));
    store.close().await;
}

#[tokio::test]
async fn reset_password_revokes_every_credential_and_clears_attempts() {
    let store = store().await;
    let accounts = service(&store);
    let actor = accounts
        .create_user(
            &test_authority(),
            &user("Bob"),
            Password::new("first password"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    let session = store.create_session(&actor).await.unwrap().token;
    let issued = accounts
        .create_user_token(&test_authority(), &user("bob"), "agent")
        .await
        .unwrap();
    insert_oauth_state(&store, &actor.id).await;
    let now = now_secs();
    sqlx::query(
        "INSERT INTO auth_login_user_attempts (source, username, failures, window_started_at)
         VALUES ('192.0.2.1', 'bob', 5, ?)",
    )
    .bind(now)
    .execute(store.db().pool())
    .await
    .unwrap();

    accounts
        .reset_password(
            &test_authority(),
            &user("bob"),
            Password::new("second password"),
        )
        .await
        .unwrap();

    assert!(
        store
            .resolve_credential(&session_credential(&session))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .resolve_credential(&machine_credential(issued.token.expose()))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        accounts
            .list_user_tokens(&test_authority(), &user("bob"))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(oauth_state_is_revoked(&store, &actor.id).await);
    let attempts: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM auth_login_user_attempts WHERE username = 'bob'")
            .fetch_one(store.db().pool())
            .await
            .unwrap();
    assert_eq!(attempts, 0);
    assert_eq!(
        store
            .authenticate(attempt("Bob", "first password"))
            .await
            .unwrap(),
        AuthOutcome::Rejected
    );
    assert_eq!(
        store
            .authenticate(attempt("Bob", "second password"))
            .await
            .unwrap(),
        AuthOutcome::Authenticated(actor)
    );

    let error = accounts
        .reset_password(
            &test_authority(),
            &user("missing"),
            Password::new("another password"),
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::NotFound);
    store.close().await;
}

#[tokio::test]
async fn revoke_credentials_revokes_everything_and_rolls_back_on_failure() {
    let store = store().await;
    let accounts = service(&store);
    let actor = accounts
        .create_user(
            &test_authority(),
            &user("alice"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    let session = store.create_session(&actor).await.unwrap().token;
    let issued = accounts
        .create_user_token(&test_authority(), &user("alice"), "agent")
        .await
        .unwrap();
    insert_oauth_state(&store, &actor.id).await;

    accounts
        .revoke_credentials(&test_authority(), &user("alice"))
        .await
        .unwrap();
    assert!(
        store
            .resolve_credential(&session_credential(&session))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .resolve_credential(&machine_credential(issued.token.expose()))
            .await
            .unwrap()
            .is_none()
    );
    assert!(oauth_state_is_revoked(&store, &actor.id).await);
    assert_eq!(
        store
            .authenticate(attempt("alice", "correct horse battery"))
            .await
            .unwrap(),
        AuthOutcome::Authenticated(actor.clone())
    );

    let second = store.create_session(&actor).await.unwrap();
    let second_token = accounts
        .create_user_token(&test_authority(), &user("alice"), "second")
        .await
        .unwrap();
    insert_oauth_state(&store, &actor.id).await;
    sqlx::query(
        "CREATE TRIGGER fail_oauth_delete BEFORE DELETE ON oauth_requests
         BEGIN SELECT RAISE(ABORT, 'forced failure'); END;",
    )
    .execute(store.db().pool())
    .await
    .unwrap();
    assert!(
        accounts
            .revoke_credentials(&test_authority(), &user("alice"))
            .await
            .is_err()
    );
    assert!(
        store
            .resolve_credential(&session_credential(&second.token))
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        accounts
            .list_user_tokens(&test_authority(), &user("alice"))
            .await
            .unwrap()
            .len(),
        1
    );
    let revoked: Option<i64> =
        sqlx::query_scalar("SELECT revoked_at FROM oauth_grants WHERE id = ?")
            .bind(format!("grant-{}", actor.id))
            .fetch_optional(store.db().pool())
            .await
            .unwrap()
            .flatten();
    assert!(revoked.is_none());
    assert_eq!(
        second_token.token.expose().len(),
        MACHINE_TOKEN_PREFIX.len() + TOKEN_BYTES * 2
    );
    store.close().await;
}

#[tokio::test]
async fn sessions_and_tokens_can_be_revoked_by_category() {
    let store = store().await;
    let accounts = service(&store);
    let actor = accounts
        .create_user(
            &test_authority(),
            &user("alice"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    let session = store.create_session(&actor).await.unwrap().token;
    let issued = accounts
        .create_user_token(&test_authority(), &user("alice"), "agent")
        .await
        .unwrap();

    accounts
        .revoke_sessions(&test_authority(), &user("alice"))
        .await
        .unwrap();
    assert!(
        store
            .resolve_credential(&session_credential(&session))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .resolve_credential(&machine_credential(issued.token.expose()))
            .await
            .unwrap()
            .is_some()
    );

    let session = store.create_session(&actor).await.unwrap().token;
    accounts
        .revoke_tokens_and_oauth(&test_authority(), &user("alice"))
        .await
        .unwrap();
    assert!(
        store
            .resolve_credential(&machine_credential(issued.token.expose()))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .resolve_credential(&session_credential(&session))
            .await
            .unwrap()
            .is_some()
    );
    store.close().await;
}

#[tokio::test]
async fn change_own_password_checks_current_password_and_keeps_only_current_session() {
    let store = store().await;
    let accounts = service(&store);
    let actor = accounts
        .create_user(
            &test_authority(),
            &user("alice"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    let current = store.create_session(&actor).await.unwrap();
    let other = store.create_session(&actor).await.unwrap();
    let issued = accounts
        .create_user_token(&test_authority(), &user("alice"), "agent")
        .await
        .unwrap();
    insert_oauth_state(&store, &actor.id).await;
    let now = now_secs();
    sqlx::query(
        "INSERT INTO auth_login_user_attempts (source, username, failures, window_started_at)
         VALUES ('192.0.2.1', 'alice', 5, ?)",
    )
    .bind(now)
    .execute(store.db().pool())
    .await
    .unwrap();
    let active = session_for(&store, &current.token).await;

    let error = accounts
        .change_own_password(
            &active,
            Password::new("wrong current"),
            Password::new("new password"),
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Unauthorized);
    assert_eq!(
        store
            .authenticate(attempt("alice", "correct horse battery"))
            .await
            .unwrap(),
        AuthOutcome::Authenticated(actor.clone())
    );
    assert_eq!(
        accounts
            .list_user_tokens(&test_authority(), &user("alice"))
            .await
            .unwrap()
            .len(),
        1
    );

    accounts
        .change_own_password(
            &active,
            Password::new("correct horse battery"),
            Password::new("new password"),
        )
        .await
        .unwrap();

    assert_eq!(
        store
            .authenticate(attempt("alice", "correct horse battery"))
            .await
            .unwrap(),
        AuthOutcome::Rejected
    );
    assert_eq!(
        store
            .authenticate(attempt("alice", "new password"))
            .await
            .unwrap(),
        AuthOutcome::Authenticated(actor.clone())
    );
    assert!(
        store
            .resolve_credential(&session_credential(&current.token))
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        store
            .resolve_credential(&session_credential(&other.token))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .resolve_credential(&machine_credential(issued.token.expose()))
            .await
            .unwrap()
            .is_none()
    );
    assert!(oauth_state_is_revoked(&store, &actor.id).await);
    let attempts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM auth_login_user_attempts WHERE username = 'alice'",
    )
    .fetch_one(store.db().pool())
    .await
    .unwrap();
    assert_eq!(attempts, 0);
    store.close().await;
}

#[tokio::test]
async fn change_own_password_rejects_an_inactive_session_without_changing_the_password() {
    let store = store().await;
    let accounts = service(&store);
    let actor = accounts
        .create_user(
            &test_authority(),
            &user("alice"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    let issued = store.create_session(&actor).await.unwrap();
    let active = session_for(&store, &issued.token).await;
    accounts
        .revoke_session(&test_authority(), &issued.session.id)
        .await
        .unwrap();

    let error = accounts
        .change_own_password(
            &active,
            Password::new("correct horse battery"),
            Password::new("new password"),
        )
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Unauthorized);
    assert_eq!(
        store
            .authenticate(attempt("alice", "correct horse battery"))
            .await
            .unwrap(),
        AuthOutcome::Authenticated(actor)
    );
    store.close().await;
}

#[tokio::test]
async fn machine_tokens_are_hashed_named_listed_and_revoked() {
    let store = store().await;
    let accounts = service(&store);
    let actor = accounts
        .create_user(
            &test_authority(),
            &user("alice"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    let issued = accounts
        .create_user_token(&test_authority(), &user("ALICE"), "  CI agent  ")
        .await
        .unwrap();
    assert!(issued.token.expose().starts_with("xbl_pat_"));
    assert_eq!(issued.name, "CI agent");
    assert_eq!(
        accounts
            .list_user_tokens(&test_authority(), &user("alice"))
            .await
            .unwrap(),
        vec![UserToken {
            id: issued.id.clone(),
            name: "CI agent".to_owned(),
            created_at: issued.created_at,
        }]
    );

    let stored: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM user_tokens")
        .fetch_all(store.db().pool())
        .await
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert!(!stored[0].contains(issued.token.expose()));
    let resolved = store
        .resolve_credential(&machine_credential(issued.token.expose()))
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(resolved, ApiCredential::MachineToken(_)));
    assert_eq!(resolved.principal().actor(), &actor);

    let conflict = accounts
        .create_user_token(&test_authority(), &user("alice"), "CI agent")
        .await
        .unwrap_err();
    assert_eq!(conflict.kind(), AppErrorKind::Conflict);

    let second = accounts
        .create_user_token(&test_authority(), &user("alice"), "laptop")
        .await
        .unwrap();
    assert_eq!(
        accounts
            .list_user_tokens(&test_authority(), &user("alice"))
            .await
            .unwrap()
            .len(),
        2
    );
    accounts
        .revoke_user_token(&test_authority(), &second.id)
        .await
        .unwrap();
    assert!(
        store
            .resolve_credential(&machine_credential(second.token.expose()))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .resolve_credential(&machine_credential(issued.token.expose()))
            .await
            .unwrap()
            .is_some()
    );
    let error = accounts
        .revoke_user_token(&test_authority(), &second.id)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::NotFound);
    let error = accounts
        .create_user_token(&test_authority(), &user("missing"), "CI")
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::NotFound);
    store.close().await;
}

#[tokio::test]
async fn roles_and_grants_are_managed_through_the_account_service() {
    let store = store().await;
    let accounts = service(&store);
    let root = accounts
        .create_user(
            &test_authority(),
            &user("root"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    let error = accounts
        .set_instance_role(&test_authority(), &user("root"), InstanceRole::Member)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::Conflict);
    accounts
        .create_user(
            &test_authority(),
            &user("second"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    accounts
        .set_instance_role(&test_authority(), &user("root"), InstanceRole::Member)
        .await
        .unwrap();
    assert_eq!(store.admin_count().await.unwrap(), 1);
    let error = accounts
        .set_instance_role(&test_authority(), &user("missing"), InstanceRole::Member)
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::NotFound);

    accounts
        .put_project_grant(&user("root"), &project("PROJ"), ProjectRole::Read)
        .await
        .unwrap();
    accounts
        .put_project_grant(&user("root"), &project("PROJ"), ProjectRole::Write)
        .await
        .unwrap();
    let account = accounts
        .account(&test_authority(), &user("root"))
        .await
        .unwrap();
    assert_eq!(
        account.projects,
        vec![UserProjectGrant {
            project_id: ProjectId::new("PROJ"),
            role: ProjectRole::Write,
        }]
    );
    let error = accounts
        .remove_project_grant(&test_authority(), &user("root"), &project("missing"))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), AppErrorKind::NotFound);
    accounts
        .remove_project_grant(&test_authority(), &user("root"), &project("PROJ"))
        .await
        .unwrap();
    assert!(
        accounts
            .account(&test_authority(), &user("root"))
            .await
            .unwrap()
            .projects
            .is_empty()
    );
    assert_eq!(
        accounts
            .account(&test_authority(), &user(root.id.as_str()))
            .await
            .unwrap_err()
            .kind(),
        AppErrorKind::NotFound
    );
    store.close().await;
}

#[tokio::test]
async fn changes_made_by_another_store_are_visible_immediately() {
    let dir = scratch_dir("accounts-two-stores");
    let path = dir.join("auth.db");
    let config = test_config(3600);
    let primary = TestStore::open(&path, &config).await;
    let external = TestStore::open(&path, &config).await;
    let primary_accounts = service(&primary);
    let external_accounts = service(&external);
    assert_eq!(primary.mode().await.unwrap(), crate::auth::AuthMode::Local);

    let actor = external_accounts
        .create_user(
            &test_authority(),
            &user("alice"),
            Password::new("correct horse battery"),
            InstanceRole::Admin,
        )
        .await
        .unwrap();
    assert_eq!(
        primary.mode().await.unwrap(),
        crate::auth::AuthMode::Required
    );
    let token = external.create_session(&actor).await.unwrap().token;
    let credential = primary
        .resolve_credential(&session_credential(&token))
        .await
        .unwrap()
        .expect("the session is visible");
    assert!(credential.principal().projects().is_empty());

    external_accounts
        .put_project_grant(&user("alice"), &project("PROJ"), ProjectRole::Write)
        .await
        .unwrap();
    let credential = primary
        .resolve_credential(&session_credential(&token))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        credential
            .principal()
            .projects()
            .get(&ProjectId::new("proj")),
        Some(&ProjectRole::Write)
    );

    external_accounts
        .remove_project_grant(&test_authority(), &user("alice"), &project("PROJ"))
        .await
        .unwrap();
    let credential = primary
        .resolve_credential(&session_credential(&token))
        .await
        .unwrap()
        .unwrap();
    assert!(credential.principal().projects().is_empty());

    external_accounts
        .reset_password(
            &test_authority(),
            &user("alice"),
            Password::new("another correct horse"),
        )
        .await
        .unwrap();
    assert!(
        primary
            .resolve_credential(&session_credential(&token))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        primary_accounts
            .account(&test_authority(), &user("alice"))
            .await
            .unwrap()
            .sessions
            .len(),
        0
    );

    primary.close().await;
    external.close().await;
}
