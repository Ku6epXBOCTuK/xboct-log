use std::path::PathBuf;

use clap::{Args, Subcommand};

#[derive(Debug, Args)]
pub(super) struct RestoreArgs {
    #[command(subcommand)]
    pub(super) action: Option<RestoreCommand>,
    #[arg(
        long,
        value_name = "dir",
        global = true,
        env = "XBOCT_LOG_DATA",
        help = "folder for the database, media, backups and logs"
    )]
    pub(super) data: Option<PathBuf>,
    #[arg(
        long,
        value_name = "port",
        global = true,
        allow_hyphen_values = true,
        env = "XBOCT_LOG_PORT",
        help = "port of the server, refused while it answers (default: the port in <data>/instance.json)"
    )]
    pub(super) port: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum RestoreCommand {
    #[command(about = "list the snapshots in the backup folder")]
    List,
    #[command(about = "replace the database with a snapshot while the server is stopped")]
    Apply {
        #[arg(value_name = "snapshot", help = "path to the snapshot")]
        source: PathBuf,
    },
}
