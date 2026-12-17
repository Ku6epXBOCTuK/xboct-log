mod ulower;

pub(crate) use ulower::register as register_ulower;

use std::{
    future::Future,
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use sqlx::{
    Sqlite, SqliteConnection, SqlitePool, Transaction,
    pool::PoolConnection,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use tokio::sync::Mutex;

use crate::error::Result;
use crate::media::{CreatedFile, PendingFile};

pub struct Db {
    pool: SqlitePool,
    path: PathBuf,
    restore_lock: Mutex<()>,
}

impl Db {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let memory = path == Path::new(":memory:");

        if !memory
            && let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)?;
        }

        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(if memory { 1 } else { 5 })
            .after_connect(|conn, _meta| Box::pin(async move { ulower::register(conn).await }))
            .connect_with(options)
            .await?;

        Ok(Self {
            pool,
            path: path.to_path_buf(),
            restore_lock: Mutex::new(()),
        })
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub async fn table_exists(&self, name: &str) -> Result<bool> {
        crate::sql::table_exists(self.pool(), name).await
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn restore_lock(&self) -> &Mutex<()> {
        &self.restore_lock
    }

    pub async fn begin(&self) -> Result<Tx> {
        let inner = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        Ok(Tx {
            inner: Some(inner),
            pool: self.pool.clone(),
            files: FileJournal::default(),
        })
    }

    pub async fn migrate(&self) -> Result<()> {
        crate::migrations::migrate(self.pool()).await
    }

    pub async fn close(self) {
        self.pool.close().await;
    }
}

pub enum ConnRef<'a> {
    Pool(PoolConnection<Sqlite>),
    Tx(&'a mut SqliteConnection),
}

impl Deref for ConnRef<'_> {
    type Target = SqliteConnection;

    fn deref(&self) -> &Self::Target {
        match self {
            Self::Pool(connection) => connection,
            Self::Tx(connection) => connection,
        }
    }
}

impl DerefMut for ConnRef<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match self {
            Self::Pool(connection) => connection,
            Self::Tx(connection) => connection,
        }
    }
}

pub trait Sql {
    fn conn(&mut self) -> impl Future<Output = Result<ConnRef<'_>>> + Send;
}

impl Sql for &Db {
    async fn conn(&mut self) -> Result<ConnRef<'_>> {
        Ok(ConnRef::Pool(self.pool().acquire().await?))
    }
}

impl Sql for &Arc<Db> {
    async fn conn(&mut self) -> Result<ConnRef<'_>> {
        Ok(ConnRef::Pool(self.pool().acquire().await?))
    }
}

impl Sql for &mut Tx {
    async fn conn(&mut self) -> Result<ConnRef<'_>> {
        Ok(ConnRef::Tx(self))
    }
}

impl Sql for &mut SqliteConnection {
    async fn conn(&mut self) -> Result<ConnRef<'_>> {
        Ok(ConnRef::Tx(self))
    }
}

impl<S: Sql + Send + ?Sized> Sql for &mut S {
    async fn conn(&mut self) -> Result<ConnRef<'_>> {
        (**self).conn().await
    }
}

pub enum WriteTarget<'a> {
    Db(&'a Db),
    ArcDb(&'a Arc<Db>),
    Tx(&'a mut Tx),
}

impl<'a> From<&'a Db> for WriteTarget<'a> {
    fn from(db: &'a Db) -> Self {
        Self::Db(db)
    }
}

impl<'a> From<&'a Arc<Db>> for WriteTarget<'a> {
    fn from(db: &'a Arc<Db>) -> Self {
        Self::ArcDb(db)
    }
}

impl<'a> From<&'a mut Tx> for WriteTarget<'a> {
    fn from(tx: &'a mut Tx) -> Self {
        Self::Tx(tx)
    }
}

#[derive(Default)]
struct FileJournal {
    created: Vec<CreatedFile>,
    deletions: Vec<PendingFile>,
}

#[derive(Debug, Clone, Copy)]
struct FileSavepoint {
    created: usize,
    deletions: usize,
}

impl FileJournal {
    fn mark(&self) -> FileSavepoint {
        FileSavepoint {
            created: self.created.len(),
            deletions: self.deletions.len(),
        }
    }

    async fn rollback_to(&mut self, mark: FileSavepoint) {
        let discarded = self.created.split_off(mark.created);
        self.deletions.truncate(mark.deletions);
        for file in discarded {
            file.remove().await;
        }
    }

    async fn discard(&mut self) {
        for file in self.created.drain(..) {
            file.remove().await;
        }
        self.deletions.clear();
    }

    fn discard_sync(&mut self) {
        for file in self.created.drain(..) {
            file.remove_sync();
        }
        self.deletions.clear();
    }
}

async fn apply_pending_deletion(pool: &SqlitePool, deletion: PendingFile) {
    if !deletion.remove().await {
        return;
    }
    if let Err(error) = sqlx::query("DELETE FROM pending_file_deletions WHERE attachment_id = ?")
        .bind(deletion.attachment_id())
        .execute(pool)
        .await
    {
        tracing::warn!(
            attachment_id = %deletion.attachment_id(),
            %error,
            "cannot clear a completed attachment deletion"
        );
    }
}

pub struct Tx {
    inner: Option<Transaction<'static, Sqlite>>,
    pool: SqlitePool,
    files: FileJournal,
}

macro_rules! item_savepoint {
    () => {
        "call_item"
    };
}

const SAVEPOINT_SQL: &str = concat!("SAVEPOINT ", item_savepoint!());
const RELEASE_SAVEPOINT_SQL: &str = concat!("RELEASE SAVEPOINT ", item_savepoint!());
const ROLLBACK_SAVEPOINT_SQL: &str = concat!("ROLLBACK TO SAVEPOINT ", item_savepoint!());

impl Tx {
    pub(crate) fn record_created_file(&mut self, file: CreatedFile) {
        self.files.created.push(file);
    }

    pub(crate) fn record_pending_deletion(&mut self, file: PendingFile) {
        self.files.deletions.push(file);
    }

    async fn begin_savepoint(&mut self) -> Result<FileSavepoint> {
        sqlx::query(SAVEPOINT_SQL).execute(&mut **self).await?;
        Ok(self.files.mark())
    }

    async fn rollback_savepoint(&mut self, mark: FileSavepoint) -> Result<()> {
        sqlx::query(ROLLBACK_SAVEPOINT_SQL)
            .execute(&mut **self)
            .await?;
        self.files.rollback_to(mark).await;
        sqlx::query(RELEASE_SAVEPOINT_SQL)
            .execute(&mut **self)
            .await?;
        Ok(())
    }

    async fn release_savepoint(&mut self) -> Result<()> {
        sqlx::query(RELEASE_SAVEPOINT_SQL)
            .execute(&mut **self)
            .await?;
        Ok(())
    }

    pub async fn map_items<I, T, E, S: ?Sized, F>(
        &mut self,
        items: I,
        state: &S,
        mut f: F,
    ) -> Result<Vec<Result<T, E>>>
    where
        I: IntoIterator,
        F: AsyncFnMut(&mut Tx, usize, I::Item, &S) -> Result<T, E>,
    {
        let mut results = Vec::new();
        for (index, item) in items.into_iter().enumerate() {
            let mark = self.begin_savepoint().await?;
            let result = f(self, index, item, state).await;
            match result {
                Ok(value) => {
                    self.release_savepoint().await?;
                    results.push(Ok(value));
                }
                Err(error) => {
                    self.rollback_savepoint(mark).await?;
                    results.push(Err(error));
                }
            }
        }
        Ok(results)
    }

    pub async fn commit(mut self) -> Result<()> {
        let inner = self
            .inner
            .take()
            .expect("the transaction is active until commit");
        if let Err(error) = inner.commit().await {
            self.files.discard().await;
            return Err(error.into());
        }
        let deletions = std::mem::take(&mut self.files.deletions);
        self.files.created.clear();
        for deletion in deletions {
            apply_pending_deletion(&self.pool, deletion).await;
        }
        Ok(())
    }

    pub async fn rollback(mut self) -> Result<()> {
        let inner = self
            .inner
            .take()
            .expect("the transaction is active until rollback");
        let outcome = inner.rollback().await;
        self.files.discard().await;
        outcome?;
        Ok(())
    }
}

impl Drop for Tx {
    fn drop(&mut self) {
        self.files.discard_sync();
    }
}

impl Deref for Tx {
    type Target = sqlx::SqliteConnection;

    fn deref(&self) -> &Self::Target {
        self.inner
            .as_ref()
            .expect("the transaction is active while borrowed")
    }
}

impl DerefMut for Tx {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.inner
            .as_mut()
            .expect("the transaction is active while borrowed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::{AppError, AppErrorKind};

    async fn memory_db() -> Db {
        let db = Db::open(":memory:").await.unwrap();
        sqlx::query("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL)")
            .execute(db.pool())
            .await
            .unwrap();
        db
    }

    async fn note_count(db: &Db) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM notes")
            .fetch_one(db.pool())
            .await
            .unwrap()
    }

    async fn write_note(tx: &mut Tx, index: usize, body: &str, _: &()) -> Result<()> {
        sqlx::query("INSERT INTO notes (id, body) VALUES (?, ?)")
            .bind(index as i64)
            .bind(body)
            .execute(&mut **tx)
            .await
            .map_err(|error| AppError::unexpected(error.to_string()))?;
        if index == 1 {
            return Err(AppError::unexpected("fail after write"));
        }
        Ok(())
    }

    #[tokio::test]
    async fn map_items_rolls_back_only_the_failing_item() {
        let db = memory_db().await;
        let mut tx = db.begin().await.unwrap();
        let results = tx
            .map_items(["first", "second", "third"], &(), write_note)
            .await
            .unwrap();
        tx.commit().await.unwrap();

        assert_eq!(results.len(), 3);
        assert!(results[0].is_ok());
        assert!(results[1].is_err());
        assert!(results[2].is_ok());
        assert_eq!(note_count(&db).await, 2);
        let bodies: Vec<String> = sqlx::query_scalar("SELECT body FROM notes ORDER BY id")
            .fetch_all(db.pool())
            .await
            .unwrap();
        assert_eq!(bodies, ["first", "third"]);
    }

    fn scratch_dir() -> std::path::PathBuf {
        xboct_log_test_support::scratch_dir("db")
    }

    async fn remove_scratch_dir(dir: std::path::PathBuf) {
        for _ in 0..50 {
            match std::fs::remove_dir_all(&dir) {
                Ok(()) => return,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
                Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn applies_the_pragmas() {
        let dir = scratch_dir();
        let path = dir.join("nested/tasks.db");

        let db = Db::open(&path).await.unwrap();
        assert!(path.exists());

        let journal: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(db.pool())
            .await
            .unwrap();
        let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(db.pool())
            .await
            .unwrap();
        let busy_timeout: i64 = sqlx::query_scalar("PRAGMA busy_timeout")
            .fetch_one(db.pool())
            .await
            .unwrap();

        assert_eq!(journal, "wal");
        assert_eq!(foreign_keys, 1);
        assert_eq!(busy_timeout, 5_000);

        db.close().await;
        remove_scratch_dir(dir).await;
    }

    #[tokio::test]
    async fn waits_for_a_concurrent_writer() {
        let dir = scratch_dir();
        let db = Db::open(dir.join("tasks.db")).await.unwrap();
        sqlx::query("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL)")
            .execute(db.pool())
            .await
            .unwrap();

        let mut holder = db.pool().acquire().await.unwrap();
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *holder)
            .await
            .unwrap();

        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let pool = db.pool().clone();
        let mut writer = tokio::spawn(async move {
            let mut connection = pool.acquire().await.unwrap();
            started_tx.send(()).unwrap();
            sqlx::query("INSERT INTO notes (body) VALUES ('waits')")
                .execute(&mut *connection)
                .await
        });

        started_rx.await.unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(200), &mut writer)
                .await
                .is_err(),
            "the second writer must wait for the lock"
        );

        sqlx::query("ROLLBACK").execute(&mut *holder).await.unwrap();
        drop(holder);

        let result = tokio::time::timeout(Duration::from_secs(5), writer)
            .await
            .unwrap()
            .unwrap();
        result.unwrap();

        let body: String = sqlx::query_scalar("SELECT body FROM notes")
            .fetch_one(db.pool())
            .await
            .unwrap();
        assert_eq!(body, "waits");

        db.close().await;
        remove_scratch_dir(dir).await;
    }

    #[tokio::test]
    async fn reports_a_busy_write_as_a_conflict() {
        let dir = scratch_dir();
        let db = Db::open(dir.join("tasks.db")).await.unwrap();
        sqlx::query("CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL)")
            .execute(db.pool())
            .await
            .unwrap();

        let mut holder = db.pool().acquire().await.unwrap();
        sqlx::query("BEGIN IMMEDIATE")
            .execute(&mut *holder)
            .await
            .unwrap();

        let mut writer = db.pool().acquire().await.unwrap();
        sqlx::query("PRAGMA busy_timeout = 0")
            .execute(&mut *writer)
            .await
            .unwrap();
        let error = sqlx::query("INSERT INTO notes (body) VALUES ('blocked')")
            .execute(&mut *writer)
            .await
            .unwrap_err();

        assert_eq!(AppError::from(error).kind(), AppErrorKind::Conflict);

        sqlx::query("ROLLBACK").execute(&mut *holder).await.unwrap();
        drop(holder);
        drop(writer);

        db.close().await;
        remove_scratch_dir(dir).await;
    }

    #[tokio::test]
    async fn commits_a_transaction() {
        let db = memory_db().await;

        let mut tx = db.begin().await.unwrap();
        sqlx::query("INSERT INTO notes (body) VALUES ('kept')")
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();

        assert_eq!(note_count(&db).await, 1);
    }

    #[tokio::test]
    async fn rolls_back_on_drop() {
        let db = memory_db().await;

        {
            let mut tx = db.begin().await.unwrap();
            sqlx::query("INSERT INTO notes (body) VALUES ('dropped')")
                .execute(&mut *tx)
                .await
                .unwrap();
        }

        assert_eq!(note_count(&db).await, 0);
    }

    #[tokio::test]
    async fn rolls_back_explicitly() {
        let db = memory_db().await;

        let mut tx = db.begin().await.unwrap();
        sqlx::query("INSERT INTO notes (body) VALUES ('dropped')")
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.rollback().await.unwrap();

        assert_eq!(note_count(&db).await, 0);
    }

    #[tokio::test]
    async fn creates_the_database_directory() {
        let dir = scratch_dir();

        let db = Db::open(dir.join("a/b/tasks.db")).await.unwrap();
        db.close().await;

        assert!(dir.join("a/b/tasks.db").exists());
        remove_scratch_dir(dir).await;
    }

    #[tokio::test]
    async fn registers_ulower_on_every_connection() {
        let dir = scratch_dir();
        let db = Db::open(dir.join("tasks.db")).await.unwrap();
        let mut connections = Vec::new();
        for _ in 0..5 {
            connections.push(db.pool().acquire().await.unwrap());
        }

        for mut connection in connections {
            let lowered: String = sqlx::query_scalar("SELECT ULOWER(?)")
                .bind("Привет ΣΟΦΟΣ")
                .fetch_one(&mut *connection)
                .await
                .unwrap();
            assert_eq!(lowered, "привет σοφος");
        }

        db.close().await;
        remove_scratch_dir(dir).await;
    }

    #[tokio::test]
    async fn lowercases_like_the_node_function() {
        let db = memory_db().await;
        let cases = [
            ("Привет", "привет"),
            ("İstanbul", "i\u{307}stanbul"),
            ("ΟΣ", "ος"),
            ("Σ", "σ"),
            ("ABC", "abc"),
            ("", ""),
        ];

        for (input, expected) in cases {
            let lowered: String = sqlx::query_scalar("SELECT ULOWER(?)")
                .bind(input)
                .fetch_one(db.pool())
                .await
                .unwrap();
            assert_eq!(lowered, expected, "ULOWER({input})");
        }

        let null: Option<String> = sqlx::query_scalar("SELECT ULOWER(NULL)")
            .fetch_one(db.pool())
            .await
            .unwrap();
        assert_eq!(null, None);
    }

    #[tokio::test]
    async fn lowercases_non_text_values_like_sqlite_text() {
        let db = memory_db().await;
        let integer: String = sqlx::query_scalar("SELECT ULOWER(123)")
            .fetch_one(db.pool())
            .await
            .unwrap();
        let real: String = sqlx::query_scalar("SELECT ULOWER(12.5)")
            .fetch_one(db.pool())
            .await
            .unwrap();
        let blob: String = sqlx::query_scalar("SELECT ULOWER(X'4142')")
            .fetch_one(db.pool())
            .await
            .unwrap();

        assert_eq!(integer, "123");
        assert_eq!(real, "12.5");
        assert_eq!(blob, "ab");
    }
}
