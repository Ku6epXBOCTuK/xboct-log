#![forbid(unsafe_code)]

mod args;
mod health;
mod instance;
mod restore;
mod user;

use std::{
    fs,
    io::{self, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{ExitCode, Stdio},
    sync::Arc,
    time::Duration,
};

use chrono::{Local, SecondsFormat, Utc};
use tracing::{Event, Subscriber, info};
use tracing_subscriber::{
    Layer,
    fmt::{FmtContext, FormatEvent, FormatFields, MakeWriter, format::Writer},
    layer::SubscriberExt,
    registry::LookupSpan,
    util::SubscriberInitExt,
};
use xboct_log_core::{
    Config, DataDir, Db, Events, MediaStore, ensure_inbox, prune_activity, prune_request_log,
    start_scheduler,
};
use xboct_log_server::{
    AppState, SqliteSessionStore, WebDir,
    accounts::DatabaseProjects,
    app,
    auth::{AuthMode, AuthRuntime},
    oauth::{OAuthRuntime, PublicOrigin},
};

use crate::args::{APP_NAME, Invocation, Options, parse};

const FORCED_EXIT: Duration = Duration::from_secs(5);

#[tokio::main]
async fn main() -> ExitCode {
    match parse() {
        Invocation::Openapi(path) => match write_openapi(&path) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => fail(&message),
        },
        Invocation::Restore(options) => match restore::run(options).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => fail(&message),
        },
        Invocation::User(options) => match user::run(options).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => fail(&message),
        },
        Invocation::Serve(options) => match run(options).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => fail(&message),
        },
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("{APP_NAME}: {message}");
    ExitCode::FAILURE
}

fn write_openapi(path: &Path) -> Result<(), String> {
    let document = serde_json::to_string_pretty(&xboct_log_server::openapi::document())
        .map_err(|error| error.to_string())?;
    fs::write(path, format!("{document}\n"))
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

async fn run(options: Options) -> Result<(), String> {
    let data = DataDir::new(options.data.clone())?;
    let web = Arc::new(WebDir::open(web_dir()?)?);
    let instance_file = data.instance_file();
    let log_file = data.log_file();
    let instance_id = instance::InstanceId::read_or_create(&data)?;

    for dir in [
        data.root().to_path_buf(),
        data.logs(),
        data.media(),
        data.backups(),
    ] {
        fs::create_dir_all(&dir)
            .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    }
    install_tracing(&log_file);

    if let Some(running) = health::check(options.port).await {
        match running.instance_id {
            Some(running_id) if running_id == instance_id => {}
            Some(running_id) => {
                return Err(format!(
                    "port {} on {} is used by another {APP_NAME} with the instance id {running_id}; this instance expects {instance_id}; stop it or pick another port with --port <n>",
                    options.port, options.host
                ));
            }
            None => {
                return Err(format!(
                    "port {} on {} answers but does not report its instance id, so this instance cannot confirm it is {instance_id}; stop it or pick another port with --port <n>",
                    options.port, options.host
                ));
            }
        }
        let url = format!("http://{}:{}/", options.host, options.port);
        info!("already running at {url}");
        if options.open {
            open_browser(&url);
        }
        return Ok(());
    }

    if let Some(previous) = instance::Instance::read(&instance_file)
        && previous.pid != std::process::id()
    {
        info!("stale instance {}", previous.pid);
    }
    instance::Instance::remove(&instance_file);

    let config = Config::from_env(data.clone()).map_err(|error| error.to_string())?;
    let explicit_origin = config
        .public_url
        .as_deref()
        .map(PublicOrigin::parse)
        .transpose()?;
    if explicit_origin.is_none() && !is_loopback_host(&options.host) {
        return Err(format!(
            "--host {} requires XBOCT_LOG_PUBLIC_URL=https://<public-host>",
            options.host
        ));
    }

    let db = Arc::new(
        Db::open(&config.data.db())
            .await
            .map_err(|error| error.to_string())?,
    );
    db.migrate().await.map_err(|error| error.to_string())?;
    MediaStore::new(config.data.media())
        .recover_at_startup(&db)
        .await
        .map_err(|error| error.to_string())?;
    prune_activity(&db, config.activity_keep_days, Local::now())
        .await
        .map_err(|error| error.to_string())?;
    prune_request_log(&db, config.request_log_keep_days, Local::now())
        .await
        .map_err(|error| error.to_string())?;
    ensure_inbox(&db).await.map_err(|error| error.to_string())?;

    let projects = Arc::new(DatabaseProjects::new(db.clone()));
    let runtime = AuthRuntime::open(&config, projects)
        .await
        .map_err(|error| error.to_string())?;
    let auth = runtime.auth();
    let accounts = runtime.accounts();
    let auth_mode = auth.mode().await.map_err(|error| error.to_string())?;
    let admin_count = auth
        .admin_count()
        .await
        .map_err(|error| error.to_string())?;
    if requires_administrator(&options.host, explicit_origin.as_ref())
        && (auth_mode == AuthMode::Local || admin_count == 0)
    {
        let exposure = if is_loopback_host(&options.host) {
            "XBOCT_LOG_PUBLIC_URL needs at least one administrator".to_owned()
        } else {
            format!("--host {} needs at least one administrator", options.host)
        };
        return Err(format!(
            "{exposure}; create one with '{} user add <name> --admin' before serving a public origin or binding to a non-loopback address",
            APP_NAME
        ));
    }
    let listener = match tokio::net::TcpListener::bind((options.host.as_str(), options.port)).await
    {
        Ok(listener) => listener,
        Err(_) => {
            return Err(format!(
                "port {} on {} is busy; pick another with --port <n>, or --port 0 for any free port",
                options.port, options.host
            ));
        }
    };
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let origin = match explicit_origin {
        Some(origin) => origin,
        None => PublicOrigin::loopback(&options.host, port)?,
    };
    let oauth = OAuthRuntime::production(origin);

    let sessions = Arc::new(
        SqliteSessionStore::open(config.data.sessions_db())
            .await
            .map_err(|error| error.to_string())?,
    );

    start_scheduler(db.clone(), config.data.backups(), config.backup.clone());

    let hook_enabled = hook_enabled(&options.host);
    let state = AppState {
        db: db.clone(),
        config: Arc::new(config),
        events: Arc::new(Events::new()),
        sessions: sessions.clone(),
        auth: auth.clone(),
        accounts,
        oauth: oauth.clone(),
        web,
        instance_id,
    };

    let display_host = if options.host == "0.0.0.0" {
        "127.0.0.1"
    } else {
        options.host.as_str()
    };
    let url = format!("http://{display_host}:{port}/");
    instance::Instance {
        pid: std::process::id(),
        port,
        url: url.clone(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
    .write(&instance_file)
    .map_err(|error| format!("cannot write {}: {error}", instance_file.display()))?;
    info!("listening on {url} (data: {})", data.root().display());
    info!("oauth issuer: {}", oauth.origin.as_str());
    if options.open {
        open_browser(&url);
    }

    axum::serve(
        listener,
        app(state, hook_enabled).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        let signal = wait_for_signal().await;
        info!("stopping on {signal}");
        tokio::spawn(async {
            tokio::time::sleep(FORCED_EXIT).await;
            std::process::exit(0);
        });
    })
    .await
    .map_err(|error| error.to_string())?;

    instance::Instance::remove(&instance_file);
    sessions.close().await;
    runtime.close().await;
    db.pool().close().await;
    Ok(())
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]") || host.starts_with("127.")
}

fn requires_administrator(host: &str, origin: Option<&PublicOrigin>) -> bool {
    !is_loopback_host(host) || origin.is_some_and(|origin| !origin.is_loopback())
}

fn web_dir() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("cannot find the executable path: {error}"))?;
    web_dir_for(&exe)
}

fn web_dir_for(exe: &Path) -> Result<PathBuf, String> {
    let parent = exe
        .parent()
        .ok_or_else(|| format!("{} has no parent folder", exe.display()))?;
    Ok(parent.join("web"))
}

fn hook_enabled(host: &str) -> bool {
    let host = host.trim().trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

fn install_tracing(log_file: &Path) {
    let path = log_file.to_path_buf();
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .event_format(NodeLine)
                .with_ansi(false)
                .with_writer(LogMakeWriter { path })
                .with_filter(tracing_subscriber::filter::LevelFilter::INFO),
        )
        .init();
}

struct NodeLine;

impl<S, N> FormatEvent<S, N> for NodeLine
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> std::fmt::Result {
        let stamp = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        write!(writer, "{stamp} ")?;
        ctx.field_format().format_fields(writer.by_ref(), event)?;
        writeln!(writer)
    }
}

struct LogMakeWriter {
    path: PathBuf,
}

impl<'a> MakeWriter<'a> for LogMakeWriter {
    type Writer = LogWriter;

    fn make_writer(&'a self) -> Self::Writer {
        LogWriter {
            path: self.path.clone(),
        }
    }
}

struct LogWriter {
    path: PathBuf,
}

impl Write for LogWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let console = io::stderr().write_all(buffer);
        let file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut file| file.write_all(buffer));
        if let Err(error) = file {
            let _ = writeln!(
                io::stderr(),
                "{APP_NAME}: cannot write {}: {error}",
                self.path.display()
            );
        }
        console.map(|()| buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        io::stderr().flush()
    }
}

fn open_browser(url: &str) {
    let mut command = if cfg!(target_os = "windows") {
        let mut command = std::process::Command::new("cmd");
        command.args(["/c", "start", "", url]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command
    } else if cfg!(target_os = "macos") {
        let mut command = std::process::Command::new("open");
        command.arg(url);
        command
    } else {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(url);
        command
    };

    if command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_err()
    {
        eprintln!("{APP_NAME}: open {url} in a browser");
    }
}

async fn wait_for_signal() -> &'static str {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => "SIGINT",
                    _ = terminate.recv() => "SIGTERM",
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
                "SIGINT"
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
        "SIGINT"
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{hook_enabled, requires_administrator, web_dir_for};

    #[test]
    fn resolves_the_spa_folder_next_to_the_executable() {
        let dir = xboct_log_test_support::scratch_dir("cli-web");
        let exe = dir.join("xboct-log.exe");
        assert_eq!(web_dir_for(&exe).unwrap(), PathBuf::from(&dir).join("web"));
        assert_eq!(
            web_dir_for(Path::new("xboct-log")).unwrap(),
            PathBuf::from("web")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn enables_the_hook_only_on_loopback_addresses() {
        for host in ["127.0.0.1", "localhost", "[::1]", "::1"] {
            assert!(hook_enabled(host), "{host}");
        }
        for host in ["0.0.0.0", "192.168.1.2", "example.local"] {
            assert!(!hook_enabled(host), "{host}");
        }
    }

    #[test]
    fn requires_an_administrator_on_public_origins_and_non_loopback_hosts() {
        let public =
            xboct_log_server::oauth::PublicOrigin::parse("https://tracker.example").unwrap();
        let local = xboct_log_server::oauth::PublicOrigin::parse("http://127.0.0.1:45881").unwrap();

        assert!(!requires_administrator("127.0.0.1", None));
        assert!(!requires_administrator("127.0.0.1", Some(&local)));
        assert!(requires_administrator("127.0.0.1", Some(&public)));
        assert!(requires_administrator("0.0.0.0", None));
    }
}
