use crate::BackupsError;
use schemars::JsonSchema;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::{DateTime, Datelike, Local, Timelike};

use crate::{AppError, BackupConfig, Db, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum BackupKind {
    Daily,
    Weekly,
    Manual,
    Auto,
}

impl BackupKind {
    pub fn directory(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Manual => "manual",
            Self::Auto => "auto",
        }
    }

    fn keep(self, config: &BackupConfig) -> Option<u32> {
        match self {
            Self::Daily => config.daily_keep,
            Self::Weekly => config.weekly_keep,
            Self::Auto => config.auto_keep,
            Self::Manual => None,
        }
    }
}

pub fn file_name(kind: BackupKind, now: DateTime<Local>) -> String {
    let stamp = match kind {
        BackupKind::Daily => local_date(now),
        BackupKind::Weekly => iso_week(now),
        BackupKind::Manual | BackupKind::Auto => {
            format!(
                "{}-{}.{:03}",
                local_date(now),
                local_time(now),
                now.timestamp_subsec_millis()
            )
        }
    };
    format!("xboct-log-{stamp}.db")
}

fn local_date(now: DateTime<Local>) -> String {
    format!("{:04}-{:02}-{:02}", now.year(), now.month(), now.day())
}

fn local_time(now: DateTime<Local>) -> String {
    format!("{:02}{:02}{:02}", now.hour(), now.minute(), now.second())
}

fn iso_week(now: DateTime<Local>) -> String {
    let week = now.date_naive().iso_week();
    format!("{}-W{:02}", week.year(), week.week())
}

fn remove_optional(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn candidate_name(base: &str, attempt: u32) -> String {
    if attempt == 0 {
        return base.to_owned();
    }
    let stem = base.strip_suffix(".db").unwrap_or(base);
    format!("{stem}-{attempt:02}.db")
}

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn temporary_path(target: &Path) -> PathBuf {
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let mut path = target.as_os_str().to_os_string();
    path.push(format!(".tmp-{}-{sequence}", std::process::id()));
    PathBuf::from(path)
}

pub fn prune(dir: &Path, keep: Option<u32>) -> Result<()> {
    let Some(keep) = keep else {
        return Ok(());
    };
    let mut files: Vec<(std::time::SystemTime, String)> = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".db") {
            continue;
        }
        files.push((entry.metadata()?.modified()?, name));
    }
    files.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| right.1.cmp(&left.1)));
    let keep = usize::try_from(keep).unwrap_or(usize::MAX);
    for (_, name) in files.into_iter().skip(keep) {
        remove_optional(&dir.join(name))?;
    }
    Ok(())
}

pub async fn run_backup(
    db: &Db,
    dir: &Path,
    config: &BackupConfig,
    kind: BackupKind,
    now: DateTime<Local>,
) -> Result<BackupFile> {
    let target_dir = dir.join(kind.directory());
    std::fs::create_dir_all(&target_dir)?;
    let base = file_name(kind, now);
    let backup = match kind {
        BackupKind::Daily | BackupKind::Weekly => {
            copy_database_once(db, &target_dir, &base, kind).await?
        }
        BackupKind::Manual | BackupKind::Auto => {
            copy_database_unique(db, &target_dir, &base, kind).await?
        }
    };
    if let Some(keep) = kind.keep(config) {
        prune(&target_dir, Some(keep))?;
    }
    Ok(backup)
}

async fn copy_database_once(
    db: &Db,
    dir: &Path,
    base: &str,
    kind: BackupKind,
) -> Result<BackupFile> {
    let target = dir.join(base);
    if target.is_file() {
        return backup_file(kind, dir, base);
    }
    match copy_database(db, dir, base).await {
        Ok(()) => backup_file(kind, dir, base),
        Err(_error) if target.is_file() => backup_file(kind, dir, base),
        Err(error) => Err(error),
    }
}

pub(crate) async fn copy_database_unique(
    db: &Db,
    dir: &Path,
    base: &str,
    kind: BackupKind,
) -> Result<BackupFile> {
    let mut attempt = 0_u32;
    loop {
        let name = candidate_name(base, attempt);
        let target = dir.join(&name);
        match copy_database(db, dir, &name).await {
            Ok(()) => return backup_file(kind, dir, &name),
            Err(_error) if target.is_file() => {
                attempt = attempt
                    .checked_add(1)
                    .ok_or_else(|| BackupsError::NoFreeFileName {
                        name: base.to_owned(),
                    })?;
            }
            Err(error) => return Err(error),
        }
    }
}

async fn copy_database(db: &Db, dir: &Path, name: &str) -> Result<()> {
    let target = dir.join(name);
    let temporary = temporary_path(&target);
    let vacuum = sqlx::query("VACUUM INTO ?")
        .bind(temporary.to_string_lossy().into_owned())
        .execute(db.pool())
        .await;
    if let Err(error) = vacuum {
        let primary = AppError::from(error);
        return match remove_optional(&temporary) {
            Ok(()) => Err(primary),
            Err(cleanup) => Err(BackupsError::CleanupFailed {
                primary: Box::new(primary),
                name: name.to_owned(),
                cleanup,
            }
            .into()),
        };
    }

    let linked = std::fs::hard_link(&temporary, &target);
    let cleanup = remove_optional(&temporary);
    match (linked, cleanup) {
        (Ok(()), Ok(())) => Ok(()),
        (Ok(()), Err(cleanup)) => Err(BackupsError::TemporaryNotRemoved {
            name: name.to_owned(),
            cleanup,
        }
        .into()),
        (Err(error), Ok(())) => Err(AppError::from(error)),
        (Err(error), Err(cleanup)) => {
            let primary = AppError::from(error);
            Err(BackupsError::CleanupFailed {
                primary: Box::new(primary),
                name: name.to_owned(),
                cleanup,
            }
            .into())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, JsonSchema)]
pub struct BackupFile {
    pub kind: BackupKind,
    pub name: String,
    pub size: u64,
    pub mtime: String,
}

fn backup_file(kind: BackupKind, dir: &Path, name: &str) -> Result<BackupFile> {
    let metadata = std::fs::metadata(dir.join(name))?;
    backup_item(kind, name, &metadata)
}

fn backup_item(kind: BackupKind, name: &str, metadata: &std::fs::Metadata) -> Result<BackupFile> {
    let modified = metadata.modified()?;
    Ok(BackupFile {
        kind,
        name: name.to_owned(),
        size: metadata.len(),
        mtime: iso_timestamp(modified),
    })
}

pub fn list_backups(dir: &Path) -> Result<Vec<BackupFile>> {
    let mut files = Vec::new();
    for kind in [
        BackupKind::Auto,
        BackupKind::Daily,
        BackupKind::Weekly,
        BackupKind::Manual,
    ] {
        let kind_dir = dir.join(kind.directory());
        let entries = match std::fs::read_dir(&kind_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(AppError::from(error)),
        };
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".db") {
                continue;
            }
            let metadata = entry.metadata()?;
            if !metadata.is_file() {
                continue;
            }
            files.push(backup_item(kind, &name, &metadata)?);
        }
    }
    files.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    Ok(files)
}

fn iso_timestamp(modified: std::time::SystemTime) -> String {
    let time: DateTime<chrono::Utc> = modified.into();
    time.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use crate::BackupConfig;

    fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(year, month, day, hour, minute, second)
            .single()
            .unwrap()
    }

    fn config() -> BackupConfig {
        crate::Config::from_lookup(crate::DataDir::new(".").unwrap(), |_| None)
            .unwrap()
            .backup
    }

    #[test]
    fn builds_the_backup_file_names() {
        let now = at(2026, 1, 4, 3, 15, 0);
        assert_eq!(file_name(BackupKind::Daily, now), "xboct-log-2026-01-04.db");
        assert_eq!(file_name(BackupKind::Weekly, now), "xboct-log-2026-W01.db");
        assert_eq!(
            file_name(BackupKind::Manual, now),
            "xboct-log-2026-01-04-031500.000.db"
        );
        assert_eq!(
            file_name(BackupKind::Auto, now),
            "xboct-log-2026-01-04-031500.000.db"
        );
    }

    #[test]
    fn uses_the_iso_week_of_the_local_date() {
        let now = at(2025, 12, 29, 3, 0, 0);
        assert_eq!(file_name(BackupKind::Weekly, now), "xboct-log-2026-W01.db");
    }

    fn scratch_dir() -> PathBuf {
        xboct_log_test_support::scratch_dir("backup")
    }

    #[tokio::test]
    async fn writes_a_readable_snapshot() {
        let dir = scratch_dir();
        let db = Db::open(dir.join("tasks.db")).await.unwrap();
        sqlx::query("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL)")
            .execute(db.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO notes (body) VALUES ('kept')")
            .execute(db.pool())
            .await
            .unwrap();

        let backup = run_backup(
            &db,
            &dir.join("backups"),
            &config(),
            BackupKind::Manual,
            at(2026, 1, 4, 3, 15, 0),
        )
        .await
        .unwrap();

        assert_eq!(backup.kind, BackupKind::Manual);
        assert_eq!(backup.name, "xboct-log-2026-01-04-031500.000.db");
        let path = dir.join("backups/manual").join(&backup.name);
        assert!(path.exists());

        db.close().await;
        let snapshot = Db::open(&path).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM notes")
            .fetch_one(snapshot.pool())
            .await
            .unwrap();
        assert_eq!(count, 1);
        snapshot.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn keeps_two_manual_snapshots_from_the_same_instant() {
        let dir = scratch_dir();
        let db = Db::open(dir.join("tasks.db")).await.unwrap();
        let backups = dir.join("backups");
        let now = at(2026, 1, 4, 3, 15, 0);

        let first = run_backup(&db, &backups, &config(), BackupKind::Manual, now)
            .await
            .unwrap();
        let second = run_backup(&db, &backups, &config(), BackupKind::Manual, now)
            .await
            .unwrap();

        assert_ne!(first.name, second.name);
        let first_path = backups.join("manual").join(&first.name);
        let second_path = backups.join("manual").join(&second.name);
        assert!(first_path.is_file());
        assert!(second_path.is_file());
        assert_eq!(list_backups(&backups).unwrap().len(), 2);

        db.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn keeps_an_existing_daily_snapshot() {
        let dir = scratch_dir();
        let db = Db::open(dir.join("tasks.db")).await.unwrap();
        sqlx::query("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL)")
            .execute(db.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO notes (body) VALUES ('first')")
            .execute(db.pool())
            .await
            .unwrap();
        let backups = dir.join("backups");
        let now = at(2026, 1, 4, 3, 0, 0);

        let first = run_backup(&db, &backups, &config(), BackupKind::Daily, now)
            .await
            .unwrap();
        sqlx::query("INSERT INTO notes (body) VALUES ('second')")
            .execute(db.pool())
            .await
            .unwrap();
        let second = run_backup(&db, &backups, &config(), BackupKind::Daily, now)
            .await
            .unwrap();

        assert_eq!(first.name, second.name);
        let path = backups.join("daily").join(&first.name);
        db.close().await;
        let snapshot = Db::open(&path).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM notes")
            .fetch_one(snapshot.pool())
            .await
            .unwrap();
        assert_eq!(count, 1);
        snapshot.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn takes_a_consistent_snapshot_under_concurrent_writes() {
        let dir = scratch_dir();
        let db = Arc::new(Db::open(dir.join("tasks.db")).await.unwrap());
        sqlx::query(
            "CREATE TABLE pairs (left_value INTEGER NOT NULL, right_value INTEGER NOT NULL)",
        )
        .execute(db.pool())
        .await
        .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let writer = {
            let db = Arc::clone(&db);
            let stop = Arc::clone(&stop);
            tokio::spawn(async move {
                let mut value = 0_i64;
                while !stop.load(Ordering::SeqCst) {
                    let mut tx = db.pool().begin().await.unwrap();
                    sqlx::query("INSERT INTO pairs (left_value, right_value) VALUES (?, ?)")
                        .bind(value)
                        .bind(value)
                        .execute(&mut *tx)
                        .await
                        .unwrap();
                    value += 1;
                    tx.commit().await.unwrap();
                }
            })
        };

        let backups = dir.join("backups");
        let now = at(2026, 1, 4, 3, 15, 0);
        let mut backups_saved = Vec::new();
        for _ in 0..5 {
            backups_saved.push(
                run_backup(&db, &backups, &config(), BackupKind::Manual, now)
                    .await
                    .unwrap(),
            );
        }
        stop.store(true, Ordering::SeqCst);
        writer.await.unwrap();

        for backup in backups_saved {
            let path = backups.join("manual").join(&backup.name);
            let snapshot = Db::open(&path).await.unwrap();
            let verdict: String = sqlx::query_scalar("PRAGMA integrity_check")
                .fetch_one(snapshot.pool())
                .await
                .unwrap();
            assert_eq!(verdict, "ok");
            let mismatched: i64 =
                sqlx::query_scalar("SELECT count(*) FROM pairs WHERE left_value != right_value")
                    .fetch_one(snapshot.pool())
                    .await
                    .unwrap();
            assert_eq!(mismatched, 0);
            snapshot.close().await;
        }

        let db = Arc::try_unwrap(db).ok().unwrap();
        db.close().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn lists_snapshots_newest_first() {
        let dir = scratch_dir();
        let daily = dir.join("daily");
        std::fs::create_dir_all(&daily).unwrap();
        std::fs::write(daily.join("xboct-log-2026-01-03.db"), b"old").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        let manual = dir.join("manual");
        std::fs::create_dir_all(&manual).unwrap();
        std::fs::write(manual.join("xboct-log-2026-01-04-030000.db"), b"new").unwrap();

        let files = list_backups(&dir).unwrap();

        assert_eq!(files.len(), 2);
        assert_eq!(files[0].kind, BackupKind::Manual);
        assert_eq!(files[0].size, 3);
        assert!(files[0].mtime.ends_with('Z'));
        assert_eq!(files[1].kind, BackupKind::Daily);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reports_listing_errors() {
        let dir = scratch_dir();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("manual"), b"not a directory").unwrap();

        assert!(list_backups(&dir).is_err());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn prunes_the_old_names() {
        let dir = scratch_dir();
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["xboct-log-1.db", "xboct-log-2.db", "xboct-log-3.db"] {
            std::fs::write(dir.join(name), b"x").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::fs::write(dir.join("notes.txt"), b"x").unwrap();

        prune(&dir, Some(2)).unwrap();

        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            vec![
                "notes.txt".to_owned(),
                "xboct-log-2.db".to_owned(),
                "xboct-log-3.db".to_owned()
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn keeps_everything_when_the_limit_is_off() {
        let dir = scratch_dir();
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["xboct-log-1.db", "xboct-log-2.db"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }

        prune(&dir, None).unwrap();

        assert!(dir.join("xboct-log-1.db").exists());
        assert!(dir.join("xboct-log-2.db").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reports_prune_errors() {
        let dir = scratch_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let not_a_directory = dir.join("file");
        std::fs::write(&not_a_directory, b"x").unwrap();

        assert!(prune(&not_a_directory, Some(1)).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
