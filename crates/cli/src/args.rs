use std::path::PathBuf;

mod restore;
mod user;
use restore::RestoreArgs;
pub use restore::RestoreCommand;
use user::UserArgs;
pub use user::{AppCommand, TokenCommand, UserCommand};

use clap::{Args, Parser, Subcommand, error::ErrorKind};

pub use xboct_log_core::APP_NAME;
const DEFAULT_HOST: &str = "127.0.0.1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    Serve(Options),
    Restore(Restore),
    User(User),
    Openapi(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub port: u16,
    pub host: String,
    pub data: PathBuf,
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub action: UserCommand,
    pub data: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restore {
    pub action: RestoreCommand,
    pub data: PathBuf,
    pub port: Option<u16>,
}

#[derive(Debug, Parser)]
#[command(
    name = APP_NAME,
    bin_name = APP_NAME,
    version,
    disable_help_subcommand = true,
    args_conflicts_with_subcommands = true,
    subcommand_negates_reqs = true,
    after_help = "The port and the data folder can also come from XBOCT_LOG_PORT and\nXBOCT_LOG_DATA. An instance is identified by both, so every instance needs its\nown pair."
)]
struct Cli {
    #[command(flatten)]
    serve: ServeArgs,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Args)]
struct ServeArgs {
    #[arg(
        long,
        value_name = "port",
        allow_hyphen_values = true,
        env = "XBOCT_LOG_PORT",
        required_unless_present = "openapi",
        help = "port to listen on, 0 picks a free one"
    )]
    port: Option<u16>,
    #[arg(
        long,
        value_name = "dir",
        env = "XBOCT_LOG_DATA",
        required_unless_present = "openapi",
        help = "folder for the database, media, backups and logs"
    )]
    data: Option<PathBuf>,
    #[arg(
        long,
        value_name = "host",
        env = "XBOCT_LOG_HOST",
        default_value = DEFAULT_HOST,
        help = "address to bind (default 127.0.0.1)"
    )]
    host: String,
    #[arg(long = "no-open", help = "do not open the browser")]
    no_open: bool,
    #[arg(
        long,
        value_name = "file",
        help = "write the openapi document to <file> and exit"
    )]
    openapi: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(
        about = "list the snapshots or replace the database with a snapshot while the server is stopped"
    )]
    Restore(RestoreArgs),
    #[command(about = "manage accounts, project grants and machine tokens")]
    User(UserArgs),
}

impl Cli {
    fn into_invocation(self) -> Result<Invocation, clap::Error> {
        if let Some(command) = self.command {
            return match command {
                Command::Restore(args) => Ok(Invocation::Restore(Restore {
                    action: args.action.unwrap_or(RestoreCommand::List),
                    data: args.data.ok_or_else(missing_data)?,
                    port: args.port,
                })),
                Command::User(args) => Ok(Invocation::User(User {
                    action: args.action,
                    data: args.data.ok_or_else(missing_data)?,
                })),
            };
        }
        if let Some(path) = self.serve.openapi {
            return Ok(Invocation::Openapi(path));
        }
        let port = self
            .serve
            .port
            .expect("clap requires --port unless --openapi is set");
        let data = self
            .serve
            .data
            .expect("clap requires --data unless --openapi is set");
        Ok(Invocation::Serve(Options {
            port,
            host: self.serve.host,
            data,
            open: !self.serve.no_open,
        }))
    }
}

fn missing_data() -> clap::Error {
    clap::Error::raw(
        ErrorKind::MissingRequiredArgument,
        "--data <dir> or XBOCT_LOG_DATA is required",
    )
}

pub fn parse() -> Invocation {
    Cli::parse()
        .into_invocation()
        .unwrap_or_else(|error| error.exit())
}

#[cfg(test)]
mod tests {
    use xboct_log_core::ProjectRole;

    use super::*;

    fn parse_args(args: &[&str]) -> Result<Invocation, clap::Error> {
        let mut argv = vec![APP_NAME.to_string()];
        argv.extend(args.iter().map(|value| (*value).to_string()));
        Cli::try_parse_from(argv).and_then(Cli::into_invocation)
    }

    fn serve(args: &[&str]) -> Options {
        match parse_args(args).unwrap() {
            Invocation::Serve(options) => options,
            other => panic!("expected a serve invocation, got {other:?}"),
        }
    }

    fn restore(args: &[&str]) -> Restore {
        match parse_args(args).unwrap() {
            Invocation::Restore(options) => options,
            other => panic!("expected a restore invocation, got {other:?}"),
        }
    }

    fn user(args: &[&str]) -> User {
        match parse_args(args).unwrap() {
            Invocation::User(options) => options,
            other => panic!("expected a user invocation, got {other:?}"),
        }
    }

    #[test]
    fn reads_every_flag() {
        let options = serve(&[
            "--port",
            "0",
            "--host",
            "0.0.0.0",
            "--data",
            "C:/data",
            "--no-open",
        ]);
        assert_eq!(options.port, 0);
        assert_eq!(options.host, "0.0.0.0");
        assert_eq!(options.data, PathBuf::from("C:/data"));
        assert!(!options.open);
    }

    #[test]
    fn opens_the_browser_by_default() {
        let options = serve(&["--port", "1234", "--data", "C:/data"]);
        assert!(options.open);
    }

    #[test]
    fn rejects_removed_flags() {
        for args in [
            &["--port", "1234", "--data", "C:/data", "--portable"][..],
            &["--port", "1234", "--data", "C:/data", "--web", "C:/app"][..],
            &["restore", "--data", "C:/data", "--db", "C:/x.db"][..],
            &["restore", "--data", "C:/data", "--backups", "C:/b"][..],
        ] {
            let error = parse_args(args).unwrap_err();
            assert!(error.to_string().contains("unexpected argument"), "{error}");
        }
    }

    #[test]
    fn takes_the_flag_value_from_an_equals_sign() {
        let options = serve(&["--port=1234", "--data=C:/data"]);
        assert_eq!(options.port, 1234);
        assert_eq!(options.data, PathBuf::from("C:/data"));
    }

    #[test]
    fn lets_clap_handle_metadata_flags() {
        let error = parse_args(&["--help"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::DisplayHelp);
        let help = error.to_string();
        assert!(help.contains("--data"));
        assert!(!help.contains("--portable"));
        assert!(!help.contains("--web"));
        assert!(help.contains("restore"));
        assert!(help.contains("user"));

        let error = parse_args(&["--version"]).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::DisplayVersion);
        assert!(error.to_string().contains(env!("CARGO_PKG_VERSION")));

        assert_eq!(
            parse_args(&["--openapi", "openapi.json"]).unwrap(),
            Invocation::Openapi(PathBuf::from("openapi.json"))
        );
    }

    #[test]
    fn lists_the_snapshots_by_default() {
        let options = restore(&["restore", "--data", "C:/data"]);
        assert_eq!(options.action, RestoreCommand::List);
        assert_eq!(options.data, PathBuf::from("C:/data"));
    }

    #[test]
    fn reads_the_restore_flags() {
        let options = restore(&[
            "restore",
            "apply",
            "C:/snaps/manual/xboct-log.db",
            "--data",
            "C:/data",
            "--port",
            "45881",
        ]);
        assert_eq!(
            options.action,
            RestoreCommand::Apply {
                source: PathBuf::from("C:/snaps/manual/xboct-log.db")
            }
        );
        assert_eq!(options.data, PathBuf::from("C:/data"));
        assert_eq!(options.port, Some(45881));
    }

    #[test]
    fn reads_restore_flags_before_and_after_the_command() {
        let options = restore(&["restore", "--data", "C:/data", "apply", "C:/snap.db"]);
        assert_eq!(
            options.action,
            RestoreCommand::Apply {
                source: PathBuf::from("C:/snap.db")
            }
        );
        assert_eq!(options.data, PathBuf::from("C:/data"));

        let options = restore(&["restore", "list", "--data", "C:/other"]);
        assert_eq!(options.action, RestoreCommand::List);
        assert_eq!(options.data, PathBuf::from("C:/other"));
    }

    #[test]
    fn parses_a_user_command_without_a_password() {
        let options = user(&["user", "add", "alice", "--data", "C:/data"]);
        assert_eq!(
            options.action,
            UserCommand::Add {
                username: "alice".to_string(),
                admin: false,
            }
        );
        assert_eq!(options.data, PathBuf::from("C:/data"));
    }

    #[test]
    fn parses_roles_into_enums() {
        let options = user(&["user", "add", "alice", "--admin", "--data", "C:/data"]);
        assert_eq!(
            options.action,
            UserCommand::Add {
                username: "alice".to_string(),
                admin: true,
            }
        );

        let options = user(&["user", "grant", "bob", "ALP", "write", "--data", "C:/data"]);
        assert_eq!(
            options.action,
            UserCommand::Grant {
                username: "bob".to_string(),
                project_id: "ALP".to_string(),
                role: ProjectRole::Write,
            }
        );

        let error =
            parse_args(&["user", "grant", "bob", "ALP", "owner", "--data", "C:/data"]).unwrap_err();
        assert!(
            error.to_string().contains("role must be read or write"),
            "{error}"
        );
    }

    #[test]
    fn parses_token_commands() {
        let options = user(&[
            "user", "token", "create", "alice", "--name", "CI agent", "--data", "C:/data",
        ]);
        assert_eq!(
            options.action,
            UserCommand::Token {
                action: TokenCommand::Create {
                    username: "alice".to_string(),
                    name: "CI agent".to_string(),
                },
            }
        );
        assert_eq!(options.data, PathBuf::from("C:/data"));

        let options = user(&["user", "token", "list", "alice", "--data", "C:/data"]);
        assert_eq!(
            options.action,
            UserCommand::Token {
                action: TokenCommand::List {
                    username: "alice".to_string(),
                },
            }
        );

        let options = user(&["user", "token", "revoke", "abc123", "--data", "C:/data"]);
        assert_eq!(
            options.action,
            UserCommand::Token {
                action: TokenCommand::Revoke {
                    token_id: "abc123".to_string(),
                },
            }
        );

        let options = user(&["user", "--data", "C:/data", "token", "list", "alice"]);
        assert_eq!(
            options.action,
            UserCommand::Token {
                action: TokenCommand::List {
                    username: "alice".to_string(),
                },
            }
        );

        let error =
            parse_args(&["user", "token", "create", "alice", "--data", "C:/data"]).unwrap_err();
        assert!(error.to_string().contains("--name <label>"), "{error}");
    }
}
