use schemars::JsonSchema;

use std::{
    fmt,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Local};
use serde::Serialize;
use sqlx::{Connection, Row, SqliteConnection, sqlite::SqliteConnectOptions};

use crate::{AppError, BackupKind, Db, MissingEntity, RelativePath, Result};

const SQLITE_HEADER: &[u8; 15] = b"SQLite format 3";

pub struct BackupPath<'a>(&'a Path);

impl<'a> BackupPath<'a> {
    pub fn new(path: &'a Path) -> Self {
        Self(path)
    }
}

impl fmt::Display for BackupPath<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0.display())
    }
}

impl MissingEntity for BackupPath<'_> {
    const ENTITY: &'static str = "backup";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SnapshotInfo {
    pub projects: i64,
    pub tasks: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct RestoreOutcome {
    pub snapshot: SnapshotInfo,
    #[serde(rename = "safetyPath")]
    pub safety_path: String,
}

pub fn resolve_backup(dir: &Path, kind: BackupKind, name: &RelativePath) -> Result<PathBuf> {
    if dir.as_os_str().is_empty() {
        return Err(AppError::validation(
            "the backup directory is not configured",
        ));
    }
    let path = name.resolve_under(&dir.join(kind.directory()));
    if !path.is_file() {
        return Err(AppError::missing(&BackupPath::new(&path)));
    }
    Ok(path)
}

fn remove_optional_file(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(AppError::from(error)),
    }
}

fn with_cleanup(primary: AppError, cleanup: Result<()>) -> AppError {
    match cleanup {
        Ok(()) => primary,
        Err(cleanup) => AppError::unexpected(format!("{primary}; cleanup failed: {cleanup}")),
    }
}

fn header_looks_like_database(path: &Path) -> Result<bool> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut header = [0_u8; 15];
    match file.read_exact(&mut header) {
        Ok(()) => Ok(&header == SQLITE_HEADER),
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(error) => Err(AppError::from(error)),
    }
}

async fn open_read_only(path: &Path) -> Result<SqliteConnection> {
    let options = SqliteConnectOptions::new().filename(path).read_only(true);
    let mut connection = SqliteConnection::connect_with(&options)
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;
    crate::db::register_ulower(&mut connection)
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;
    Ok(connection)
}

fn drop_sidecars(path: &Path) -> Result<()> {
    for suffix in ["-wal", "-shm"] {
        let mut sidecar = path.as_os_str().to_os_string();
        sidecar.push(suffix);
        remove_optional_file(Path::new(&sidecar))?;
    }
    Ok(())
}

fn drop_empty_sidecars(path: &Path) -> Result<()> {
    let mut wal = path.as_os_str().to_os_string();
    wal.push("-wal");
    match std::fs::metadata(&wal) {
        Ok(metadata) if metadata.len() != 0 => return Ok(()),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(AppError::from(error)),
    }
    drop_sidecars(path)
}

pub async fn inspect_snapshot(path: &Path) -> Result<SnapshotInfo> {
    if !path.is_file() {
        return Err(AppError::missing(&BackupPath::new(path)));
    }
    if !header_looks_like_database(path)? {
        return Err(AppError::validation(format!(
            "not a SQLite database: {}",
            path.display()
        )));
    }

    let mut connection = open_read_only(path).await?;

    let verdict: String = sqlx::query("PRAGMA integrity_check")
        .fetch_one(&mut connection)
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?
        .get(0);
    if verdict != "ok" {
        return Err(AppError::validation(format!(
            "integrity check failed: {verdict}"
        )));
    }

    let table: Option<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_optional(&mut connection)
    .await
    .map_err(|error| AppError::unexpected(error.to_string()))?;
    if table.is_none() {
        return Err(AppError::validation(
            "no migration history table, this is not a backup",
        ));
    }

    let applied: Vec<i64> = sqlx::query_scalar("SELECT version FROM _sqlx_migrations")
        .fetch_all(&mut connection)
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;
    let known: Vec<i64> = crate::migrations::embedded_versions().collect();
    let unknown: Vec<i64> = applied
        .into_iter()
        .filter(|version| !known.contains(version))
        .collect();
    if !unknown.is_empty() {
        let versions = unknown
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        return Err(AppError::validation(format!(
            "the snapshot comes from a newer version, deploy it first: {versions}"
        )));
    }

    let projects: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM projects")
        .fetch_one(&mut connection)
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;
    let tasks: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tasks")
        .fetch_one(&mut connection)
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;

    connection
        .close()
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;
    drop_empty_sidecars(path)?;

    Ok(SnapshotInfo { projects, tasks })
}

fn safety_name(now: DateTime<Local>) -> String {
    let stamp = now
        .with_timezone(&chrono::Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        .replace([':', '.'], "-");
    format!("xboct-log-before-restore-{stamp}.db")
}

async fn stage_snapshot(source: &Path, staged: &Path) -> Result<()> {
    drop_sidecars(staged)?;
    remove_optional_file(staged)?;
    std::fs::copy(source, staged)?;

    let staged_db = Db::open(staged).await?;
    let migrated = staged_db.migrate().await;
    staged_db.close().await;
    let cleanup = drop_sidecars(staged);
    match migrated {
        Ok(()) => cleanup,
        Err(error) => Err(with_cleanup(error, cleanup)),
    }
}

async fn table_names(connection: &mut SqliteConnection) -> Result<Vec<String>> {
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name <> '_sqlx_migrations' ORDER BY name",
    )
    .fetch_all(&mut *connection)
    .await
    .map_err(|error| AppError::unexpected(error.to_string()))?;
    Ok(names)
}

async fn column_names(connection: &mut SqliteConnection, table: &str) -> Result<Vec<String>> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "PRAGMA table_info({})",
        quote(table)
    )))
    .fetch_all(&mut *connection)
    .await
    .map_err(|error| AppError::unexpected(error.to_string()))?;
    Ok(rows
        .iter()
        .map(|row| row.get::<String, _>("name"))
        .collect())
}

fn quote(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

async fn replace_contents(db: &Db, staged: &Path) -> Result<()> {
    let mut connection = db
        .pool()
        .acquire()
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;

    sqlx::query("ATTACH DATABASE ? AS restore")
        .bind(staged.to_string_lossy().into_owned())
        .execute(&mut *connection)
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;

    let result = copy_tables(&mut connection).await;
    let detached = sqlx::query("DETACH DATABASE restore")
        .execute(&mut *connection)
        .await;
    drop(connection);

    result?;
    detached.map_err(|error| AppError::unexpected(error.to_string()))?;
    Ok(())
}

async fn copy_tables(connection: &mut SqliteConnection) -> Result<()> {
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *connection)
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;

    let copied = copy_tables_inner(connection).await;
    match copied {
        Ok(()) => {
            sqlx::query("COMMIT")
                .execute(&mut *connection)
                .await
                .map_err(|error| AppError::unexpected(error.to_string()))?;
            Ok(())
        }
        Err(error) => {
            let rollback = sqlx::query("ROLLBACK")
                .execute(&mut *connection)
                .await
                .map(|_| ())
                .map_err(|rollback| AppError::unexpected(rollback.to_string()));
            match rollback {
                Ok(()) => Err(error),
                Err(rollback) => Err(with_cleanup(error, Err(rollback))),
            }
        }
    }
}

async fn copy_tables_inner(connection: &mut SqliteConnection) -> Result<()> {
    sqlx::query("PRAGMA defer_foreign_keys = ON")
        .execute(&mut *connection)
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;

    let tables = table_names(connection).await?;
    let mut plan: Vec<(String, String)> = Vec::with_capacity(tables.len());
    for table in &tables {
        let columns = column_names(connection, table).await?;
        let list = columns
            .iter()
            .map(|column| quote(column))
            .collect::<Vec<String>>()
            .join(", ");
        plan.push((quote(table), list));
    }

    for (quoted, _) in &plan {
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM {quoted}")))
            .execute(&mut *connection)
            .await
            .map_err(|error| AppError::unexpected(error.to_string()))?;
    }
    for (quoted, list) in &plan {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO {quoted} ({list}) SELECT {list} FROM restore.{quoted}"
        )))
        .execute(&mut *connection)
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;
    }
    Ok(())
}

async fn copy_closed_database(db_path: &Path, dir: &Path, base: &str) -> Result<PathBuf> {
    let db = Db::open(db_path).await?;
    let copied = crate::backup::copy_database_unique(&db, dir, base).await;
    db.close().await;
    copied
}

pub async fn restore_snapshot_offline(
    source: &Path,
    db_path: &Path,
    backup_dir: &Path,
    now: DateTime<Local>,
) -> Result<RestoreOutcome> {
    let snapshot = inspect_snapshot(source).await?;

    let staged = PathBuf::from(format!("{}.new", db_path.display()));
    stage_snapshot(source, &staged).await?;

    let mut safety_path = String::new();
    if db_path.is_file() {
        let manual_dir = backup_dir.join(BackupKind::Manual.directory());
        std::fs::create_dir_all(&manual_dir)?;
        let safety = match copy_closed_database(db_path, &manual_dir, &safety_name(now)).await {
            Ok(safety) => safety,
            Err(error) => return Err(with_cleanup(error, remove_optional_file(&staged))),
        };
        safety_path = safety.to_string_lossy().into_owned();
    }

    if let Err(error) = std::fs::rename(&staged, db_path) {
        return Err(with_cleanup(
            AppError::from(error),
            remove_optional_file(&staged),
        ));
    }
    drop_sidecars(db_path)?;

    Ok(RestoreOutcome {
        snapshot,
        safety_path,
    })
}

pub async fn restore_backup(
    db: &Db,
    db_path: &Path,
    backup_dir: &Path,
    kind: BackupKind,
    name: &RelativePath,
    now: DateTime<Local>,
) -> Result<RestoreOutcome> {
    let _guard = db
        .restore_lock()
        .try_lock()
        .map_err(|_| AppError::conflict("another restore is already running"))?;
    let source = resolve_backup(backup_dir, kind, name)?;
    let snapshot = inspect_snapshot(&source).await?;

    let staged = PathBuf::from(format!("{}.new", db_path.display()));
    stage_snapshot(&source, &staged).await?;

    let manual_dir = backup_dir.join(BackupKind::Manual.directory());
    std::fs::create_dir_all(&manual_dir)?;
    let safety = crate::backup::copy_database_unique(db, &manual_dir, &safety_name(now)).await?;
    let safety_path = safety.to_string_lossy().into_owned();

    let swapped = replace_contents(db, &staged).await;
    let cleanup = drop_sidecars(&staged).and_then(|()| remove_optional_file(&staged));
    match (swapped, cleanup) {
        (Ok(()), Ok(())) => {}
        (Ok(()), Err(error)) | (Err(error), Ok(())) => return Err(error),
        (Err(error), Err(cleanup)) => return Err(with_cleanup(error, Err(cleanup))),
    }

    crate::projects::ensure_inbox(db).await?;
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(db.pool())
        .await
        .map_err(|error| AppError::unexpected(error.to_string()))?;

    Ok(RestoreOutcome {
        snapshot,
        safety_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: u32) -> DateTime<Local> {
        chrono::TimeZone::with_ymd_and_hms(&Local, 2026, 1, 4, hour, 0, 0)
            .single()
            .unwrap()
    }

    async fn migrated(path: &Path) {
        let db = Db::open(path).await.unwrap();
        db.migrate().await.unwrap();
        db.close().await;
    }

    async fn project_count(path: &Path) -> i64 {
        let db = Db::open(path).await.unwrap();
        let count = sqlx::query_scalar("SELECT COUNT(*) FROM projects")
            .fetch_one(db.pool())
            .await
            .unwrap();
        db.close().await;
        count
    }

    #[test]
    fn resolves_a_backup_inside_its_kind_directory() {
        let dir = xboct_log_test_support::scratch_dir("resolve-backup");
        let manual = dir.join("manual");
        std::fs::create_dir_all(&manual).unwrap();
        let file = manual.join("snapshot.db");
        std::fs::write(&file, b"snapshot").unwrap();
        let name = RelativePath::file("snapshot.db").unwrap();

        let resolved = resolve_backup(&dir, BackupKind::Manual, &name).unwrap();

        assert_eq!(resolved, file);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn replaces_the_database_with_the_snapshot() {
        let dir = xboct_log_test_support::scratch_dir("restore-offline");
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("snapshot.db");
        migrated(&source).await;

        let db_path = dir.join("xboct-log.db");
        migrated(&db_path).await;
        let live = Db::open(&db_path).await.unwrap();
        crate::projects::ensure_inbox(&live).await.unwrap();
        live.close().await;
        assert_eq!(project_count(&db_path).await, 1);

        let outcome = restore_snapshot_offline(&source, &db_path, &dir.join("backups"), at(4))
            .await
            .unwrap();

        assert_eq!(outcome.snapshot.projects, 0);
        assert_eq!(project_count(&db_path).await, 0);
        let safety = PathBuf::from(&outcome.safety_path);
        assert!(safety.is_file());
        assert_eq!(project_count(&safety).await, 1);
        assert!(!dir.join("xboct-log.db.new").exists());
        assert!(!dir.join("xboct-log.db-wal").exists());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn restores_without_a_previous_database() {
        let dir = xboct_log_test_support::scratch_dir("restore-offline-fresh");
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("snapshot.db");
        migrated(&source).await;
        let db_path = dir.join("xboct-log.db");

        let outcome = restore_snapshot_offline(&source, &db_path, &dir.join("backups"), at(4))
            .await
            .unwrap();

        assert!(outcome.safety_path.is_empty());
        assert_eq!(project_count(&db_path).await, 0);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn restores_a_snapshot_taken_before_the_actor_columns() {
        let dir = xboct_log_test_support::scratch_dir("restore-old-schema");
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("snapshot.db");
        migrated(&source).await;

        let snapshot = Db::open(&source).await.unwrap();
        sqlx::query(
            "INSERT INTO activity (created_at, source, op, entity, entity_id, fields, changes)
             VALUES ('2026-01-01T00:00:00.000Z', 'mcp', 'tasks_list', 'task', 'X-1', '{}', '[]')",
        )
        .execute(snapshot.pool())
        .await
        .unwrap();
        sqlx::query("DROP INDEX IF EXISTS idx_activity_actor")
            .execute(snapshot.pool())
            .await
            .unwrap();
        sqlx::query("DROP INDEX IF EXISTS idx_request_log_actor")
            .execute(snapshot.pool())
            .await
            .unwrap();
        sqlx::query("ALTER TABLE activity DROP COLUMN actor")
            .execute(snapshot.pool())
            .await
            .unwrap();
        sqlx::query("ALTER TABLE request_log DROP COLUMN actor")
            .execute(snapshot.pool())
            .await
            .unwrap();
        sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 19")
            .execute(snapshot.pool())
            .await
            .unwrap();
        snapshot.close().await;

        let db_path = dir.join("xboct-log.db");
        migrated(&db_path).await;
        let live = Db::open(&db_path).await.unwrap();
        crate::projects::ensure_inbox(&live).await.unwrap();
        live.close().await;

        restore_snapshot_offline(&source, &db_path, &dir.join("backups"), at(4))
            .await
            .unwrap();

        let restored = Db::open(&db_path).await.unwrap();
        let op: String = sqlx::query_scalar("SELECT op FROM activity")
            .fetch_one(restored.pool())
            .await
            .unwrap();
        let actor: Option<String> = sqlx::query_scalar("SELECT actor FROM activity")
            .fetch_one(restored.pool())
            .await
            .unwrap();
        let migrated_again: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations WHERE version = 19")
                .fetch_one(restored.pool())
                .await
                .unwrap();
        restored.close().await;
        assert_eq!(op, "tasks_list");
        assert_eq!(actor, None);
        assert_eq!(migrated_again, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reports_sidecar_removal_errors() {
        let dir = xboct_log_test_support::scratch_dir("drop-sidecars");
        std::fs::create_dir_all(&dir).unwrap();
        let snapshot = dir.join("snapshot.db");
        std::fs::create_dir_all(format!("{}-wal", snapshot.display())).unwrap();

        assert!(drop_sidecars(&snapshot).is_err());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn refuses_a_file_that_is_not_a_snapshot() {
        let dir = xboct_log_test_support::scratch_dir("restore-offline-bad");
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("notes.db");
        std::fs::write(&source, b"not a database").unwrap();
        let db_path = dir.join("xboct-log.db");
        std::fs::write(&db_path, b"kept").unwrap();

        let error = restore_snapshot_offline(&source, &db_path, &dir.join("backups"), at(4))
            .await
            .unwrap_err();

        assert_eq!(
            error.to_string(),
            format!("not a SQLite database: {}", source.display())
        );
        assert_eq!(std::fs::read(&db_path).unwrap(), b"kept");

        let _ = std::fs::remove_dir_all(dir);
    }
}
