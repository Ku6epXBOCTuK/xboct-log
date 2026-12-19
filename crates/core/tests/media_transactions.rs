use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use xboct_log_core::{
    AppError, AttachmentId, Created, Db, MediaStore, NewTask, Tx, UnexpectedError,
    add_attachment_from_base64, copy_attachment, create_task, delete_attachment, purge_attachment,
};

fn new_task(value: Value) -> NewTask {
    serde_json::from_value(value).expect("task input")
}

fn task_with_attachment(title: &str) -> NewTask {
    new_task(json!({
        "project_id": "log",
        "title": title,
        "attachments": [{"filename": "note.txt", "content_base64": "aGVsbG8="}]
    }))
}

fn media_files(root: &Path) -> Vec<PathBuf> {
    fn collect(directory: &Path, files: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect(&path, files);
            } else if path.is_file() {
                files.push(path);
            }
        }
    }
    let mut files = Vec::new();
    collect(root, &mut files);
    files.sort();
    files
}

async fn setup(prefix: &str) -> (Db, PathBuf) {
    let media = xboct_log_test_support::scratch_dir(prefix);
    let db = Db::open(":memory:").await.expect("open");
    db.migrate().await.expect("migrate");
    sqlx::query("INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')")
        .execute(db.pool())
        .await
        .expect("project");
    (db, media)
}

async fn count(sql: &'static str, db: &Db) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(db.pool())
        .await
        .expect("count")
}

async fn fail_on_commit(tx: &mut Tx) {
    sqlx::query("PRAGMA defer_foreign_keys = ON")
        .execute(&mut **tx)
        .await
        .expect("defer foreign keys");
    sqlx::query("INSERT INTO task_tags (task_id, tag) VALUES ('missing-task', 'missing-tag')")
        .execute(&mut **tx)
        .await
        .expect("deferred violation");
}

async fn create_one(
    tx: &mut Tx,
    index: usize,
    title: &str,
    media: &PathBuf,
) -> Result<Created, AppError> {
    let created = create_task(&mut *tx, media, task_with_attachment(title)).await?;
    if index == 1 {
        return Err(UnexpectedError::InjectedWriteFailure.into());
    }
    Ok(created)
}

#[tokio::test]
async fn base64_attachment_requires_canonical_encoding() {
    let (db, media) = setup("strict-base64").await;
    let task = create_task(
        &db,
        &media,
        new_task(json!({"project_id": "log", "title": "Strict base64"})),
    )
    .await
    .expect("task");

    for content in ["A=", "cGFyaXR5=", "cGFyaXR5==", "YR==", "aGVs bG8="] {
        let error =
            add_attachment_from_base64(&db, &media, task.task.id.as_str(), "note.txt", content)
                .await
                .expect_err("non-canonical base64");
        assert_eq!(
            error.message(),
            "the content is not valid base64",
            "{content}"
        );
    }

    let created =
        add_attachment_from_base64(&db, &media, task.task.id.as_str(), "note.txt", "aGVsbG8=")
            .await
            .expect("attachment");
    assert_eq!(created.size, 5);
}

#[tokio::test]
async fn rollback_removes_files_created_by_task_and_attachment() {
    let (db, media) = setup("tx-create-rollback").await;
    let mut tx = db.begin().await.expect("transaction");

    create_task(&mut tx, &media, task_with_attachment("Rollback"))
        .await
        .expect("create");
    assert_eq!(media_files(&media).len(), 1);

    tx.rollback().await.expect("rollback");

    assert_eq!(count("SELECT count(*) FROM tasks", &db).await, 0);
    assert_eq!(count("SELECT count(*) FROM task_attachments", &db).await, 0);
    assert!(media_files(&media).is_empty());
}

#[tokio::test]
async fn dropped_transaction_removes_created_files() {
    let (db, media) = setup("tx-create-drop").await;
    {
        let mut tx = db.begin().await.expect("transaction");
        create_task(&mut tx, &media, task_with_attachment("Dropped"))
            .await
            .expect("create");
        assert_eq!(media_files(&media).len(), 1);
    }

    assert_eq!(count("SELECT count(*) FROM tasks", &db).await, 0);
    assert_eq!(count("SELECT count(*) FROM task_attachments", &db).await, 0);
    assert!(media_files(&media).is_empty());
}

#[tokio::test]
async fn failed_commit_removes_created_files_and_rolls_back_rows() {
    let (db, media) = setup("tx-create-commit-failure").await;
    let mut tx = db.begin().await.expect("transaction");
    create_task(&mut tx, &media, task_with_attachment("Commit failure"))
        .await
        .expect("create");
    fail_on_commit(&mut tx).await;

    tx.commit().await.expect_err("commit must fail");

    assert_eq!(count("SELECT count(*) FROM tasks", &db).await, 0);
    assert_eq!(count("SELECT count(*) FROM task_attachments", &db).await, 0);
    assert!(media_files(&media).is_empty());
}

#[tokio::test]
async fn savepoint_rollback_removes_only_the_failed_items_files() {
    let (db, media) = setup("tx-savepoint").await;
    let mut tx = db.begin().await.expect("transaction");
    let results = tx
        .map_items(["kept", "failed"], &media, create_one)
        .await
        .expect("savepoints");
    assert!(results[0].is_ok());
    assert!(results[1].is_err());
    assert_eq!(media_files(&media).len(), 1);
    tx.commit().await.expect("commit");

    assert_eq!(count("SELECT count(*) FROM tasks", &db).await, 1);
    assert_eq!(count("SELECT count(*) FROM task_attachments", &db).await, 1);
    assert_eq!(media_files(&media).len(), 1);
}

#[tokio::test]
async fn copy_keeps_its_file_only_when_the_outer_transaction_commits() {
    let (db, media) = setup("tx-copy").await;
    let source = create_task(&db, &media, task_with_attachment("Source"))
        .await
        .expect("source");
    let target = create_task(
        &db,
        &media,
        new_task(json!({"project_id": "log", "title": "Target"})),
    )
    .await
    .expect("target");
    let source_id = source.attachments[0].id.clone();

    let mut tx = db.begin().await.expect("transaction");
    copy_attachment(&mut tx, &media, &source_id, &target.task.id)
        .await
        .expect("copy");
    assert_eq!(media_files(&media).len(), 2);
    tx.rollback().await.expect("rollback");

    assert_eq!(count("SELECT count(*) FROM task_attachments", &db).await, 1);
    assert_eq!(media_files(&media).len(), 1);

    let mut tx = db.begin().await.expect("transaction");
    copy_attachment(&mut tx, &media, &source_id, &target.task.id)
        .await
        .expect("copy");
    tx.commit().await.expect("commit");
    assert_eq!(count("SELECT count(*) FROM task_attachments", &db).await, 2);
    assert_eq!(media_files(&media).len(), 2);
}

async fn deleted_attachment_with_file(db: &Db, media: &Path) -> AttachmentId {
    let created = create_task(db, media, task_with_attachment("Purge"))
        .await
        .expect("create");
    let id = created.attachments[0].id.clone();
    delete_attachment(db, &id).await.expect("soft delete");
    id
}

#[tokio::test]
async fn purge_rolls_back_the_row_and_file_together() {
    let (db, media) = setup("tx-purge-rollback").await;
    let id = deleted_attachment_with_file(&db, &media).await;

    let mut tx = db.begin().await.expect("transaction");
    purge_attachment(&mut tx, &media, &id).await.expect("purge");
    assert!(media_files(&media).len() == 1);
    tx.rollback().await.expect("rollback");

    assert_eq!(count("SELECT count(*) FROM task_attachments", &db).await, 1);
    assert_eq!(
        count("SELECT count(*) FROM pending_file_deletions", &db).await,
        0
    );
    assert_eq!(media_files(&media).len(), 1);
}

#[tokio::test]
async fn purge_commit_failure_leaves_the_row_and_file_then_success_removes_both() {
    let (db, media) = setup("tx-purge-commit").await;
    let id = deleted_attachment_with_file(&db, &media).await;

    let mut tx = db.begin().await.expect("transaction");
    purge_attachment(&mut tx, &media, &id).await.expect("purge");
    fail_on_commit(&mut tx).await;
    tx.commit().await.expect_err("commit must fail");

    assert_eq!(count("SELECT count(*) FROM task_attachments", &db).await, 1);
    assert_eq!(
        count("SELECT count(*) FROM pending_file_deletions", &db).await,
        0
    );
    assert_eq!(media_files(&media).len(), 1);

    let mut tx = db.begin().await.expect("transaction");
    purge_attachment(&mut tx, &media, &id).await.expect("purge");
    tx.commit().await.expect("commit");

    assert_eq!(count("SELECT count(*) FROM task_attachments", &db).await, 0);
    assert_eq!(
        count("SELECT count(*) FROM pending_file_deletions", &db).await,
        0
    );
    assert!(media_files(&media).is_empty());
}

#[tokio::test]
async fn startup_recovery_removes_orphans_and_finishes_pending_deletions() {
    let (db, media) = setup("media-recovery").await;
    let created = create_task(&db, &media, task_with_attachment("Kept"))
        .await
        .expect("create");
    let kept = media_files(&media);
    assert_eq!(kept.len(), 1);

    let orphan_dir = media.join("zz");
    std::fs::create_dir_all(&orphan_dir).expect("orphan dir");
    std::fs::write(orphan_dir.join("orphan.txt"), b"orphan").expect("orphan file");

    let pending_id = "aa000000-0000-0000-0000-000000000000";
    let pending_name = "aa000000-0000-0000-0000-000000000000.txt";
    let pending_dir = media.join("aa");
    std::fs::create_dir_all(&pending_dir).expect("pending dir");
    std::fs::write(pending_dir.join(pending_name), b"pending").expect("pending file");
    sqlx::query("INSERT INTO pending_file_deletions (attachment_id, stored_name) VALUES (?, ?)")
        .bind(pending_id)
        .bind(pending_name)
        .execute(db.pool())
        .await
        .expect("pending row");

    MediaStore::new(&media)
        .recover_at_startup(&db)
        .await
        .expect("recovery");

    assert_eq!(media_files(&media), kept);
    assert!(created.attachments[0].id.as_str().len() >= 2);
    assert_eq!(
        count("SELECT count(*) FROM pending_file_deletions", &db).await,
        0
    );
    assert_eq!(count("SELECT count(*) FROM task_attachments", &db).await, 1);
}
