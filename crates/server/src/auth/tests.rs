use std::sync::Arc;
use std::time::Duration;

use xboct_log_core::{Config, DataDir, InstanceRole};
use xboct_log_test_support::scratch_dir;

use super::*;
use crate::accounts::AccountService;

fn test_config(ttl_secs: i64) -> Config {
    let mut config = Config::from_lookup(DataDir::new(".").unwrap(), |_| None).unwrap();
    config.session_ttl_secs = ttl_secs;
    config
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

async fn store_with_config(name: &str, config: &Config) -> Arc<AuthStore> {
    Arc::new(
        AuthStore::open(scratch_dir(name).join("auth.db"), config)
            .await
            .unwrap(),
    )
}

async fn store() -> Arc<AuthStore> {
    store_with_config("auth-store", &test_config(3600)).await
}

async fn create_user(
    store: &Arc<AuthStore>,
    username: &str,
    password: &str,
    role: InstanceRole,
) -> Actor {
    AccountService::new(store.clone())
        .create_user(username, Password::new(password), role)
        .await
        .unwrap()
}

#[test]
fn derives_the_mode_from_has_users() {
    assert_eq!(AuthMode::from_has_users(false), AuthMode::Local);
    assert_eq!(AuthMode::from_has_users(true), AuthMode::Required);
}

#[tokio::test]
async fn expires_sessions() {
    let store = store_with_config("auth-expired", &test_config(-1)).await;
    let actor = create_user(&store, "Eve", "long enough password", InstanceRole::Admin).await;
    let token = store.create_session(&actor).await.unwrap().token;
    assert!(
        store
            .resolve_credential(&session_credential(&token))
            .await
            .unwrap()
            .is_none()
    );
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM auth_sessions")
        .fetch_one(store.db().pool())
        .await
        .unwrap();
    assert_eq!(count, 0);
    store.close().await;
}

#[tokio::test]
async fn throttles_a_user_and_clears_attempts_on_reset() {
    let mut config = test_config(3600);
    config.login_max_per_user = 2;
    let store = store_with_config("auth-limits", &config).await;
    let accounts = AccountService::new(store.clone());
    let actor = create_user(&store, "carol", "long enough password", InstanceRole::Admin).await;

    assert_eq!(
        store
            .authenticate(attempt("carol", "wrong password"))
            .await
            .unwrap(),
        AuthOutcome::Rejected
    );
    assert_eq!(
        store
            .authenticate(attempt("CAROL", "wrong password"))
            .await
            .unwrap(),
        AuthOutcome::Rejected
    );
    assert!(matches!(
        store
            .authenticate(attempt(" carol ", "long enough password"))
            .await
            .unwrap(),
        AuthOutcome::Throttled { retry_after_secs } if retry_after_secs >= 1
    ));

    accounts
        .reset_password("carol", Password::new("another long password"))
        .await
        .unwrap();
    assert_eq!(
        store
            .authenticate(attempt("carol", "another long password"))
            .await
            .unwrap(),
        AuthOutcome::Authenticated(actor)
    );
    store.close().await;
}

#[tokio::test]
async fn throttles_a_source_even_when_usernames_differ() {
    let mut config = test_config(3600);
    config.login_max_per_source = 2;
    let store = store_with_config("auth-source-limits", &config).await;
    create_user(&store, "dave", "long enough password", InstanceRole::Admin).await;
    let mut from_source = attempt("dave", "wrong password");
    from_source.source = "192.0.2.10".parse().unwrap();

    assert_eq!(
        store.authenticate(from_source.clone()).await.unwrap(),
        AuthOutcome::Rejected
    );
    from_source.username = "other".to_owned();
    assert_eq!(
        store.authenticate(from_source.clone()).await.unwrap(),
        AuthOutcome::Rejected
    );
    assert!(matches!(
        store.authenticate(from_source).await.unwrap(),
        AuthOutcome::Throttled { .. }
    ));

    let mut from_other = attempt("dave", "wrong password");
    from_other.source = "192.0.2.11".parse().unwrap();
    assert_eq!(
        store.authenticate(from_other).await.unwrap(),
        AuthOutcome::Rejected
    );
    store.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn password_verification_keeps_the_async_runtime_responsive() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use argon2::{Algorithm, Params, PasswordHasher as _, Version};

    let store = store().await;
    create_user(
        &store,
        "alice",
        "correct horse battery",
        InstanceRole::Admin,
    )
    .await;
    let expensive = argon2::Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(65_536, 3, 1, None).unwrap(),
    )
    .hash_password(b"correct horse battery")
    .unwrap()
    .to_string();
    sqlx::query("UPDATE users SET password_hash = ? WHERE username = 'alice'")
        .bind(expensive)
        .execute(store.db().pool())
        .await
        .unwrap();

    let ticks = Arc::new(AtomicUsize::new(0));
    let ticker_ticks = ticks.clone();
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let ticker = tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(20));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        interval.tick().await;
        let _ = ready_tx.send(());
        loop {
            interval.tick().await;
            ticker_ticks.fetch_add(1, Ordering::SeqCst);
        }
    });
    ready_rx.await.unwrap();

    let outcome = store
        .authenticate(attempt("alice", "correct horse battery"))
        .await
        .unwrap();
    let observed = ticks.load(Ordering::SeqCst);
    ticker.abort();
    assert!(matches!(outcome, AuthOutcome::Authenticated(_)));
    assert!(
        observed > 0,
        "the runtime must run other tasks while Argon2 verifies a password"
    );
    store.close().await;
}
