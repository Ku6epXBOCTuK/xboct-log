use std::{fs, process::Command};

use xboct_log_test_support::scratch_dir;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_xboct-log"))
}

#[test]
fn takes_the_data_folder_from_the_environment() {
    let dir = scratch_dir("cli-env-data");
    let output = cli()
        .args(["user", "list"])
        .env_remove("XBOCT_LOG_PORT")
        .env_remove("XBOCT_LOG_HOST")
        .env("XBOCT_LOG_DATA", &dir)
        .output()
        .expect("run xboct-log user list");
    let _ = fs::remove_dir_all(&dir);

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn reports_missing_identity_values_as_usage_errors() {
    let output = cli()
        .env_remove("XBOCT_LOG_PORT")
        .env_remove("XBOCT_LOG_HOST")
        .env_remove("XBOCT_LOG_DATA")
        .output()
        .expect("run xboct-log");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--port"), "{stderr}");
    assert!(stderr.contains("--data"), "{stderr}");

    let output = cli()
        .args(["user", "list"])
        .env_remove("XBOCT_LOG_PORT")
        .env_remove("XBOCT_LOG_HOST")
        .env_remove("XBOCT_LOG_DATA")
        .output()
        .expect("run xboct-log user list");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--data <dir> or XBOCT_LOG_DATA is required"),
        "{stderr}"
    );
}
