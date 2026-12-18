use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use xboct_log_test_support::scratch_dir;

const STARTUP: &str = "listening on";
const TIMEOUT: Duration = Duration::from_secs(10);

fn stage_app() -> PathBuf {
    let app = scratch_dir("cli-log-app");
    let source = Path::new(env!("CARGO_BIN_EXE_xboct-log"));
    let name = source.file_name().unwrap();
    fs::copy(source, app.join(name)).unwrap();
    let web = app.join("web");
    fs::create_dir_all(&web).unwrap();
    fs::write(web.join("index.html"), "<html>spa</html>").unwrap();
    fs::write(
        web.join("xboct-log-web.json"),
        format!(
            r#"{{"app":"xboct-log","version":"{}"}}"#,
            env!("CARGO_PKG_VERSION")
        ),
    )
    .unwrap();
    app
}

fn wait_for_log(path: &Path, child: &mut Child) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Ok(text) = fs::read_to_string(path)
            && text.contains(STARTUP)
        {
            return;
        }
        if let Some(status) = child.try_wait().unwrap() {
            panic!("server exited early with {status}");
        }
        assert!(
            Instant::now() < deadline,
            "log file {} did not contain {STARTUP:?}",
            path.display()
        );
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn writes_startup_logs_to_the_file_and_the_console_without_a_tty() {
    let app = stage_app();
    let data = scratch_dir("cli-log-data");
    let exe = app.join(
        Path::new(env!("CARGO_BIN_EXE_xboct-log"))
            .file_name()
            .unwrap(),
    );
    let mut child = Command::new(exe)
        .args([
            "--port",
            "0",
            "--host",
            "127.0.0.1",
            "--data",
            data.to_str().unwrap(),
            "--no-open",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let log_file = data.join("logs").join("xboct-log.log");
    wait_for_log(&log_file, &mut child);
    let _ = child.kill();
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    let file = fs::read_to_string(&log_file).unwrap();

    assert!(stderr.contains(STARTUP), "stderr: {stderr}");
    assert!(file.contains(STARTUP), "file: {file}");
    assert!(
        !stderr.contains('\u{1b}'),
        "console log must not contain ANSI escapes"
    );

    let _ = fs::remove_dir_all(app);
    let _ = fs::remove_dir_all(data);
}
