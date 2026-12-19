use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

use chrono::Utc;
use xboct_log_core::Db;
use xboct_log_test_support::scratch_dir;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_xboct-log"))
}

fn run_user(data: &Path, args: &[&str], stdin: &str) -> Output {
    let mut child = cli()
        .env("XBOCT_LOG_DATA", data)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn xboct-log");
    child
        .stdin
        .take()
        .expect("stdin pipe")
        .write_all(stdin.as_bytes())
        .expect("write stdin");
    child.wait_with_output().expect("wait for xboct-log")
}

fn assert_no_secret_in_tree(root: &Path, secret: &str) {
    let mut pending = vec![root.to_path_buf()];
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            for entry in fs::read_dir(path).unwrap() {
                pending.push(entry.unwrap().path());
            }
        } else if let Ok(bytes) = fs::read(&path) {
            assert!(
                !bytes
                    .windows(secret.len())
                    .any(|window| window == secret.as_bytes()),
                "secret found in {}",
                path.display()
            );
        }
    }
}

#[tokio::test]
async fn user_commands_read_passwords_from_stdin_and_reset_revokes_all_credentials() {
    let data = scratch_dir("cli-user-reset");
    let password = "correct horse battery";
    let new_password = "another correct horse";

    let added = run_user(
        &data,
        &["user", "add", "alice", "--admin"],
        &format!("{password}\n"),
    );
    let stdout = String::from_utf8_lossy(&added.stdout);
    let stderr = String::from_utf8_lossy(&added.stderr);
    assert!(added.status.success(), "stderr: {stderr}");
    assert!(stdout.contains("created alice as admin"), "{stdout}");
    assert!(!stdout.contains(password), "{stdout}");
    assert!(!stderr.contains(password), "{stderr}");

    let issued = run_user(
        &data,
        &["user", "token", "create", "alice", "--name", "agent"],
        "",
    );
    let stdout = String::from_utf8_lossy(&issued.stdout);
    let stderr = String::from_utf8_lossy(&issued.stderr);
    assert!(issued.status.success(), "stderr: {stderr}");
    let token = stdout
        .lines()
        .find(|line| line.starts_with("xbl_pat_"))
        .expect("token line");
    assert_eq!(stdout.matches(token).count(), 1, "{stdout}");
    assert!(stdout.contains("it will not be shown again"), "{stdout}");
    assert!(!stdout.contains(password), "{stdout}");
    assert!(!stderr.contains(password), "{stderr}");

    let db = Db::open(data.join("auth.db")).await.unwrap();
    let user_id: String = sqlx::query_scalar("SELECT id FROM users WHERE username = 'alice'")
        .fetch_one(db.pool())
        .await
        .unwrap();
    let now = Utc::now().timestamp();
    sqlx::query(
        "INSERT INTO auth_sessions (id, token_hash, user_id, created_at, expires_at)
         VALUES ('session-1', 'session-hash', ?, ?, ?)",
    )
    .bind(&user_id)
    .bind(now)
    .bind(now + 3600)
    .execute(db.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO oauth_grants (
             id, user_id, client_id, client_name, scope, resource, created_at, last_used_at
         ) VALUES ('grant-1', ?, 'client-1', 'Test App', 'mcp', 'http://127.0.0.1:45883/mcp', ?, ?)",
    )
    .bind(&user_id)
    .bind(now)
    .bind(now)
    .execute(db.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO oauth_tokens (
             token_hash, grant_id, user_id, client_id, kind, scope, resource,
             created_at, expires_at
         ) VALUES ('oauth-hash', 'grant-1', ?, 'client-1', 'access', 'mcp',
                   'http://127.0.0.1:45883/mcp', ?, ?)",
    )
    .bind(&user_id)
    .bind(now)
    .bind(now + 3600)
    .execute(db.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO oauth_codes (
             code_hash, user_id, client_id, client_name, redirect_uri, scope, resource,
             code_challenge, expires_at
         ) VALUES ('code-hash', ?, 'client-1', 'Test App', 'http://127.0.0.1:9999/callback',
                   'mcp', 'http://127.0.0.1:45883/mcp', 'challenge', ?)",
    )
    .bind(&user_id)
    .bind(now + 60)
    .execute(db.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO oauth_requests (
             id, user_id, client_id, client_name, redirect_uri, scope, resource,
             code_challenge, code_challenge_method, created_at, expires_at
         ) VALUES ('request-1', ?, 'client-1', 'Test App', 'http://127.0.0.1:9999/callback',
                   'mcp', 'http://127.0.0.1:45883/mcp', 'challenge', 'S256', ?, ?)",
    )
    .bind(&user_id)
    .bind(now)
    .bind(now + 600)
    .execute(db.pool())
    .await
    .unwrap();
    db.close().await;

    let reset = run_user(
        &data,
        &["user", "reset", "alice"],
        &format!("{new_password}\n"),
    );
    let stdout = String::from_utf8_lossy(&reset.stdout);
    let stderr = String::from_utf8_lossy(&reset.stderr);
    assert!(reset.status.success(), "stderr: {stderr}");
    assert!(
        stdout.contains("password reset for alice; sessions and sign-in attempts cleared"),
        "{stdout}"
    );
    assert!(!stdout.contains(new_password), "{stdout}");
    assert!(!stderr.contains(new_password), "{stderr}");

    let db = Db::open(data.join("auth.db")).await.unwrap();
    let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM auth_sessions")
        .fetch_one(db.pool())
        .await
        .unwrap();
    let tokens: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_tokens")
        .fetch_one(db.pool())
        .await
        .unwrap();
    let oauth_tokens: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM oauth_tokens")
        .fetch_one(db.pool())
        .await
        .unwrap();
    let oauth_codes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM oauth_codes")
        .fetch_one(db.pool())
        .await
        .unwrap();
    let oauth_requests: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM oauth_requests")
        .fetch_one(db.pool())
        .await
        .unwrap();
    let revoked_grants: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM oauth_grants WHERE revoked_at IS NOT NULL")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(
        (
            sessions,
            tokens,
            oauth_tokens,
            oauth_codes,
            oauth_requests,
            revoked_grants
        ),
        (0, 0, 0, 0, 0, 1)
    );
    db.close().await;

    assert_no_secret_in_tree(&data, password);
    assert_no_secret_in_tree(&data, new_password);
    let _ = fs::remove_dir_all(&data);
}

#[tokio::test]
async fn grant_does_not_create_a_missing_core_database() {
    let data = scratch_dir("cli-user-grant");
    let added = run_user(
        &data,
        &["user", "add", "alice", "--admin"],
        "correct horse battery\n",
    );
    assert!(
        added.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&added.stderr)
    );

    let granted = run_user(&data, &["user", "grant", "alice", "missing", "read"], "");
    let stderr = String::from_utf8_lossy(&granted.stderr);
    assert!(!granted.status.success());
    assert!(stderr.contains("not found"), "{stderr}");
    assert!(!data.join("data.db").exists());
    let _ = fs::remove_dir_all(&data);
}
