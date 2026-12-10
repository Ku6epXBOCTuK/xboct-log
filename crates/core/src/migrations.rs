use sqlx::{SqlitePool, migrate::Migrator};

use crate::error::{AppError, Result};

static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

pub(crate) fn embedded_versions() -> impl Iterator<Item = i64> {
    MIGRATOR.iter().map(|migration| migration.version)
}

pub(crate) async fn migrate(pool: &SqlitePool) -> Result<()> {
    MIGRATOR
        .run(pool)
        .await
        .map_err(|error| AppError::unexpected(format!("migration failed: {error}")))
}

#[cfg(test)]
mod tests {
    use sqlx::SqliteConnection;

    use super::*;
    use crate::Db;

    async fn applied_versions(connection: &mut SqliteConnection) -> Result<Vec<i64>> {
        let versions = sqlx::query_scalar("select version from _sqlx_migrations order by version")
            .fetch_all(connection)
            .await?;
        Ok(versions)
    }

    fn embedded_versions() -> Vec<i64> {
        MIGRATOR
            .migrations
            .iter()
            .map(|migration| migration.version)
            .collect()
    }

    async fn fresh_db() -> Db {
        let db = Db::open(":memory:").await.unwrap();
        db.migrate().await.unwrap();
        db
    }

    #[tokio::test]
    async fn applies_the_collapsed_migration() {
        let db = fresh_db().await;

        let rust_rows = applied_versions(&mut db.pool().acquire().await.unwrap())
            .await
            .unwrap();
        assert_eq!(rust_rows, embedded_versions());

        let columns: Vec<String> =
            sqlx::query_scalar("select name from pragma_table_info('tasks')")
                .fetch_all(db.pool())
                .await
                .unwrap();
        for column in ["auto_closed", "scope_id", "deleted_at", "estimate"] {
            assert!(
                columns.iter().any(|name| name == column),
                "tasks is missing {column}"
            );
        }
        assert!(
            !columns.iter().any(|name| name == "key"),
            "tasks still stores a display key"
        );
        let views: Vec<String> = sqlx::query_scalar(
            "select name from sqlite_master where type = 'view' and name in ('task_keys', 'document_keys', 'plan_members') order by name",
        )
        .fetch_all(db.pool())
        .await
        .unwrap();
        assert_eq!(views, vec!["document_keys", "plan_members", "task_keys"]);
    }

    #[tokio::test]
    async fn drops_the_node_history_tables() {
        let db = fresh_db().await;

        for table in ["schema_migrations", "schema_migrations_lock"] {
            assert!(
                !crate::sql::table_exists(db.pool(), table).await.unwrap(),
                "{table} survived the migration"
            );
        }
    }

    #[tokio::test]
    async fn creates_plan_tables_without_project_scope() {
        let db = fresh_db().await;

        let tables: Vec<String> = sqlx::query_scalar(
            "select name from sqlite_master where type = 'table' and name in
             ('plans', 'plan_positions', 'plan_notes', 'documents', 'plan_documents', 'text_revisions')
             order by name",
        )
        .fetch_all(db.pool())
        .await
        .unwrap();
        assert_eq!(
            tables,
            vec![
                "documents",
                "plan_documents",
                "plan_notes",
                "plan_positions",
                "plans",
                "text_revisions"
            ]
        );

        for table in ["plans", "plan_positions", "plan_notes", "plan_documents"] {
            let columns: Vec<String> = sqlx::query_scalar("select name from pragma_table_info(?)")
                .bind(table)
                .fetch_all(db.pool())
                .await
                .unwrap();
            assert!(
                !columns.iter().any(|name| name == "project_id"),
                "{table} is project-scoped"
            );
        }

        let item_columns: Vec<String> =
            sqlx::query_scalar("select name from pragma_table_info('plan_positions')")
                .fetch_all(db.pool())
                .await
                .unwrap();
        assert!(item_columns.iter().any(|name| name == "task_id"));
    }

    #[tokio::test]
    async fn accepts_items_from_different_projects_in_one_plan() {
        let db = fresh_db().await;

        for (id, prefix) in [("one", "ONE"), ("two", "TWO")] {
            sqlx::query(
                "insert into projects (id, prefix, name, created_at) values (?, ?, ?, '2026-01-01T00:00:00.000Z')",
            )
            .bind(id)
            .bind(prefix)
            .bind(id)
            .execute(db.pool())
            .await
            .unwrap();
        }

        for (id, project) in [("t1", "one"), ("t2", "two")] {
            sqlx::query(
                "insert into tasks (id, project_id, number, title, status, priority, created_at, updated_at)
                 values (?, ?, 1, 'task', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
            )
            .bind(id)
            .bind(project)
            .execute(db.pool())
            .await
            .unwrap();
        }

        sqlx::query(
            "insert into plans (id, name, status, created_at, updated_at)
             values ('p1', 'Plan', 'backlog', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .execute(db.pool())
        .await
        .unwrap();

        for (task, position) in [("t1", 1024), ("t2", 2048)] {
            sqlx::query(
                "insert into plan_positions (plan_id, task_id, position, is_root)
                 values ('p1', ?, ?, 1)",
            )
            .bind(task)
            .bind(position)
            .execute(db.pool())
            .await
            .unwrap();
        }

        let count: i64 =
            sqlx::query_scalar("select count(*) from plan_positions where plan_id = 'p1'")
                .fetch_one(db.pool())
                .await
                .unwrap();
        assert_eq!(count, 2);
    }

    #[tokio::test]
    async fn runs_twice_without_changes() {
        let db = fresh_db().await;
        db.migrate().await.unwrap();

        let versions = applied_versions(&mut db.pool().acquire().await.unwrap())
            .await
            .unwrap();
        assert_eq!(versions, embedded_versions());
    }

    #[tokio::test]
    async fn backfills_keys_for_plans_created_before_migration_four() {
        let db = fresh_db().await;
        for statement in [
            "DROP TABLE plan_keys",
            "DROP TABLE plan_number_high_water",
            "DELETE FROM _sqlx_migrations WHERE version = 4",
        ] {
            sqlx::query(statement).execute(db.pool()).await.unwrap();
        }
        for (id, created) in [
            ("p2", "2026-01-02T00:00:00.000Z"),
            ("p1", "2026-01-01T00:00:00.000Z"),
        ] {
            sqlx::query(
                "INSERT INTO plans (id, name, status, created_at, updated_at)
                 VALUES (?, 'Plan', 'backlog', ?, ?)",
            )
            .bind(id)
            .bind(created)
            .bind(created)
            .execute(db.pool())
            .await
            .unwrap();
        }

        db.migrate().await.unwrap();
        let keys: Vec<(String, String, i64)> =
            sqlx::query_as("SELECT plan_id, key, number FROM plan_keys ORDER BY number")
                .fetch_all(db.pool())
                .await
                .unwrap();
        assert_eq!(
            keys,
            vec![
                ("p1".into(), "PL-1".into(), 1),
                ("p2".into(), "PL-2".into(), 2)
            ]
        );
        let high: i64 = sqlx::query_scalar("SELECT last_number FROM plan_number_high_water")
            .fetch_one(db.pool())
            .await
            .unwrap();
        assert_eq!(high, 2);

        sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 4")
            .execute(db.pool())
            .await
            .unwrap();
        db.migrate().await.unwrap();
        let keys: Vec<(String, String, i64)> =
            sqlx::query_as("SELECT plan_id, key, number FROM plan_keys ORDER BY number")
                .fetch_all(db.pool())
                .await
                .unwrap();
        assert_eq!(keys.len(), 2);
    }

    #[tokio::test]
    async fn computes_document_keys_from_the_project_prefix() {
        let db = fresh_db().await;
        sqlx::query(
            "INSERT INTO projects (id, prefix, name, created_at)
             VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')",
        )
        .execute(db.pool())
        .await
        .unwrap();
        for (id, number) in [("d1", 1), ("d2", 2)] {
            sqlx::query(
                "INSERT INTO documents (id, project_id, number, kind, title, created_at, updated_at)
                 VALUES (?, 'log', ?, 'adr', 'ADR', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
            )
            .bind(id)
            .bind(number)
            .execute(db.pool())
            .await
            .unwrap();
        }
        sqlx::query(
            "INSERT INTO document_number_high_water (project_id, last_number) VALUES ('log', 2)",
        )
        .execute(db.pool())
        .await
        .unwrap();

        let keys: Vec<String> = sqlx::query_scalar("SELECT key FROM document_keys ORDER BY key")
            .fetch_all(db.pool())
            .await
            .unwrap();
        assert_eq!(keys, vec!["LOG-DOC-1", "LOG-DOC-2"]);
        let high: i64 = sqlx::query_scalar(
            "SELECT last_number FROM document_number_high_water WHERE project_id = 'log'",
        )
        .fetch_one(db.pool())
        .await
        .unwrap();
        assert_eq!(high, 2);
    }

    #[tokio::test]
    async fn refuses_a_changed_rust_checksum() {
        let db = fresh_db().await;
        sqlx::query("update _sqlx_migrations set checksum = x'00' where version = 1")
            .execute(db.pool())
            .await
            .unwrap();

        let error = db.migrate().await.unwrap_err();

        assert!(
            error.to_string().contains("migration failed"),
            "unexpected error: {error}"
        );
        let checksum: Vec<u8> =
            sqlx::query_scalar("select checksum from _sqlx_migrations where version = 1")
                .fetch_one(db.pool())
                .await
                .unwrap();
        assert_eq!(checksum, vec![0]);
    }

    #[tokio::test]
    async fn enforces_task_enums_with_check_constraints() {
        let db = fresh_db().await;
        sqlx::query(
            "INSERT INTO projects (id, prefix, name, created_at)
             VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')",
        )
        .execute(db.pool())
        .await
        .unwrap();

        for (id, number, status, priority) in
            [("t1", 1, "bogus", "low"), ("t2", 2, "open", "ultra")]
        {
            let invalid = sqlx::query(
                "INSERT INTO tasks (id, project_id, number, title, status, priority, created_at, updated_at)
                 VALUES (?, 'log', ?, 'Task', ?, ?, '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
            )
            .bind(id)
            .bind(number)
            .bind(status)
            .bind(priority)
            .execute(db.pool())
            .await
            .unwrap_err();
            assert!(
                invalid.to_string().contains("CHECK constraint failed"),
                "unexpected error: {invalid}"
            );
        }

        sqlx::query(
            "INSERT INTO tasks (id, project_id, number, title, status, priority, created_at, updated_at)
             VALUES ('t3', 'log', 3, 'Good', 'in-progress', 'critical', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .execute(db.pool())
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn refuses_to_migrate_duplicate_repositories() {
        let db = fresh_db().await;
        for statement in [
            "DROP INDEX idx_projects_repo_identity",
            "DELETE FROM _sqlx_migrations WHERE version = 13",
        ] {
            sqlx::query(statement).execute(db.pool()).await.unwrap();
        }
        for (id, slug, name, prefix, repo) in [
            ("first", "first", "First", "FIR", "github.com/acme/hooks"),
            ("second", "second", "Second", "SEC", "GitHub.com/acme/hooks"),
        ] {
            sqlx::query(
                "INSERT INTO projects (id, slug, name, prefix, repo, created_at)
                 VALUES (?, ?, ?, ?, ?, '2026-01-01T00:00:00.000Z')",
            )
            .bind(id)
            .bind(slug)
            .bind(name)
            .bind(prefix)
            .bind(repo)
            .execute(db.pool())
            .await
            .unwrap();
        }

        let error = db.migrate().await.unwrap_err();

        assert!(
            error.message().contains("duplicate project repository"),
            "unexpected error: {error}"
        );
        assert!(
            error.message().contains("first"),
            "unexpected error: {error}"
        );
        assert!(
            error.message().contains("second"),
            "unexpected error: {error}"
        );
    }

    #[tokio::test]
    async fn rewrites_legacy_comment_ids() {
        let db = fresh_db().await;
        sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 17")
            .execute(db.pool())
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO projects (id, prefix, name, created_at)
             VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')",
        )
        .execute(db.pool())
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO tasks (id, project_id, number, title, status, priority, created_at, updated_at)
             VALUES ('t1', 'log', 1, 'Task', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .execute(db.pool())
        .await
        .unwrap();
        let legacy = ["0mvih6vsa000-b209917aaedc", "0mvih6vsb000-b209917aaedd"];
        for id in legacy {
            sqlx::query(
                "INSERT INTO task_comments (id, task_id, body, created_at)
                 VALUES (?, 't1', 'old', '2026-01-01T00:00:00.000Z')",
            )
            .bind(id)
            .execute(db.pool())
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO task_revisions (task_id, field, ref_id, body, created_at)
                 VALUES ('t1', 'comment', ?, 'old', '2026-01-01T00:00:00.000Z')",
            )
            .bind(id)
            .execute(db.pool())
            .await
            .unwrap();
        }

        db.migrate().await.unwrap();

        let ids: Vec<String> = sqlx::query_scalar("SELECT id FROM task_comments ORDER BY rowid")
            .fetch_all(db.pool())
            .await
            .unwrap();
        assert_eq!(ids.len(), legacy.len());
        for id in &ids {
            assert!(crate::CommentId::parse(id).is_ok(), "{id} is not a uuid");
            assert!(!legacy.contains(&id.as_str()), "{id} was not rewritten");
        }
        let refs: Vec<(Option<String>,)> =
            sqlx::query_as("SELECT ref_id FROM task_revisions ORDER BY id")
                .fetch_all(db.pool())
                .await
                .unwrap();
        let refs: Vec<&str> = refs.iter().map(|row| row.0.as_deref().unwrap()).collect();
        assert_eq!(refs, ids.iter().map(String::as_str).collect::<Vec<_>>());

        let comments = crate::list_comments(&db, &crate::TaskKey::parse("LOG-1").unwrap())
            .await
            .unwrap();
        assert_eq!(comments.len(), legacy.len());
        for comment in &comments {
            assert!(crate::CommentId::parse(comment.id.as_str()).is_ok());
        }
        let revisions = crate::list_revisions(&db, "LOG-1", None, None)
            .await
            .unwrap();
        assert_eq!(revisions.total, legacy.len() as i64);

        sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 17")
            .execute(db.pool())
            .await
            .unwrap();
        db.migrate().await.unwrap();
        let repeated: Vec<String> =
            sqlx::query_scalar("SELECT id FROM task_comments ORDER BY rowid")
                .fetch_all(db.pool())
                .await
                .unwrap();
        assert_eq!(repeated, ids);
    }
}
