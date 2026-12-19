use crate::CommandOutcome;
use schemars::JsonSchema;
use xboct_log_core::OpsError;

use std::path::PathBuf;

use chrono::Local;
use serde::{Deserialize, Serialize};
use xboct_log_core::{
    AppError, BackupKind, RelativePath, RestoreOutcome, Result, SnapshotInfo, inspect_snapshot,
    list_backups, resolve_backup, restore_backup, run_backup,
};

use crate::{EmptyInput, Kind};

fn target_name(name: &str) -> Result<RelativePath> {
    RelativePath::file(name).ok_or_else(|| {
        AppError::from(OpsError::InvalidBackupName {
            name: name.to_string(),
        })
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TargetInput {
    pub kind: BackupKind,
    pub name: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BackupCreated {
    pub path: PathBuf,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BackupList {
    pub items: Vec<xboct_log_core::BackupFile>,
}

pub struct BackupCreate;

impl crate::Op for BackupCreate {
    const NAME: &'static str = "backup_create";
    const SUMMARY: &'static str = "Create a manual backup of the database.";
    const KIND: Kind = Kind::Command;
    const SCOPE: crate::OpScope = crate::OpScope::External;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = EmptyInput;
    type Output = BackupCreated;

    async fn run(
        ctx: &mut crate::Call<'_>,
        _input: EmptyInput,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let backup_dir = ctx.config.data.backups();
            let path = run_backup(
                &ctx.db,
                &backup_dir,
                &ctx.config.backup,
                BackupKind::Manual,
                Local::now(),
            )
            .await?;
            Ok(BackupCreated { path })
        })
        .await
    }
}

pub struct BackupListOp;

impl crate::Op for BackupListOp {
    const NAME: &'static str = "backup_list";
    const SUMMARY: &'static str = "List the existing database backups: the auto snapshots taken before MCP writes, the daily and weekly copies and the manual ones.";
    const KIND: Kind = Kind::Query;
    const MCP: bool = true;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = EmptyInput;
    type Output = BackupList;

    async fn run(
        ctx: &mut crate::Call<'_>,
        _input: EmptyInput,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let backup_dir = ctx.config.data.backups();
            Ok(BackupList {
                items: list_backups(&backup_dir)?,
            })
        })
        .await
    }
}

pub struct BackupsInspect;

impl crate::Op for BackupsInspect {
    const NAME: &'static str = "backups_inspect";
    const SUMMARY: &'static str =
        "Check a backup before restoring it: header, integrity and contents.";
    const KIND: Kind = Kind::Command;
    const SCOPE: crate::OpScope = crate::OpScope::External;
    const MCP: bool = false;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = TargetInput;
    type Output = SnapshotInfo;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: TargetInput,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let name = target_name(&input.name)?;
            let backup_dir = ctx.config.data.backups();
            let path = resolve_backup(&backup_dir, input.kind, &name)?;
            inspect_snapshot(&path).await
        })
        .await
    }
}

pub struct BackupsRestore;

impl crate::Op for BackupsRestore {
    const NAME: &'static str = "backups_restore";
    const SUMMARY: &'static str = "Replace the whole database with the chosen backup.";
    const KIND: Kind = Kind::Command;
    const SCOPE: crate::OpScope = crate::OpScope::External;
    const MCP: bool = false;
    const LAZY: bool = true;
    const ACCESS: crate::OpAccess = crate::OpAccess::Admin;

    type Input = TargetInput;
    type Output = RestoreOutcome;

    async fn run(
        ctx: &mut crate::Call<'_>,
        input: TargetInput,
    ) -> Result<CommandOutcome<Self::Output>> {
        crate::plain(async {
            let name = target_name(&input.name)?;
            let db_path = ctx.config.data.db();
            let backup_dir = ctx.config.data.backups();
            let outcome = restore_backup(
                &ctx.db,
                &db_path,
                &backup_dir,
                input.kind,
                &name,
                Local::now(),
            )
            .await?;
            let events = ctx.events.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                events.publish_reset();
            });
            Ok(outcome)
        })
        .await
    }
}
