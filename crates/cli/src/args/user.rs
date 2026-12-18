use std::path::PathBuf;

use clap::{Args, Subcommand};
use xboct_log_core::ProjectRole;

#[derive(Debug, Args)]
pub(super) struct UserArgs {
    #[command(subcommand)]
    pub(super) action: UserCommand,
    #[arg(
        long,
        value_name = "dir",
        global = true,
        env = "XBOCT_LOG_DATA",
        help = "folder for the database, media, backups and logs"
    )]
    pub(super) data: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum UserCommand {
    #[command(about = "list accounts and their project grants")]
    List,
    #[command(about = "create an account; prompts for a password")]
    Add {
        #[arg(value_name = "username")]
        username: String,
        #[arg(long, help = "grant the instance administrator role")]
        admin: bool,
    },
    #[command(about = "reset the password, sessions, tokens and sign-in attempts of an account")]
    Reset {
        #[arg(value_name = "username")]
        username: String,
    },
    #[command(about = "grant the instance administrator role to an account")]
    Promote {
        #[arg(value_name = "username")]
        username: String,
    },
    #[command(about = "replace the instance administrator role with member")]
    Demote {
        #[arg(value_name = "username")]
        username: String,
    },
    #[command(about = "grant read or write access to a project")]
    Grant {
        #[arg(value_name = "username")]
        username: String,
        #[arg(value_name = "project_id")]
        project_id: String,
        #[arg(value_name = "read|write", value_parser = parse_project_role)]
        role: ProjectRole,
    },
    #[command(about = "remove a project grant from an account")]
    Revoke {
        #[arg(value_name = "username")]
        username: String,
        #[arg(value_name = "project_id")]
        project_id: String,
    },
    #[command(about = "create, list or revoke named machine tokens")]
    Token {
        #[command(subcommand)]
        action: TokenCommand,
    },
    #[command(about = "list or disconnect OAuth applications connected to an account")]
    App {
        #[command(subcommand)]
        action: AppCommand,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum AppCommand {
    #[command(about = "list connected OAuth applications and their authorizations")]
    List {
        #[arg(value_name = "username")]
        username: String,
    },
    #[command(about = "disconnect an OAuth application from an account")]
    Revoke {
        #[arg(value_name = "username")]
        username: String,
        #[arg(value_name = "client_id")]
        client_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum TokenCommand {
    #[command(about = "create a machine token; the token is printed once")]
    Create {
        #[arg(value_name = "username")]
        username: String,
        #[arg(long, value_name = "label", help = "label shown by 'user token list'")]
        name: String,
    },
    #[command(about = "list machine tokens of an account without their secrets")]
    List {
        #[arg(value_name = "username")]
        username: String,
    },
    #[command(about = "revoke a machine token by id")]
    Revoke {
        #[arg(value_name = "token_id")]
        token_id: String,
    },
}

fn parse_project_role(value: &str) -> Result<ProjectRole, String> {
    ProjectRole::try_from(value)
}
