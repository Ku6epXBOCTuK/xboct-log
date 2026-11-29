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
        for column in ["key", "auto_closed", "scope_id", "deleted_at", "estimate"] {
            assert!(
                columns.iter().any(|name| name == column),
                "tasks is missing {column}"
            );
        }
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
             ('plans', 'plan_items', 'plan_notes', 'documents', 'plan_documents', 'text_revisions')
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
                "plan_items",
                "plan_notes",
                "plans",
                "text_revisions"
            ]
        );

        for table in ["plans", "plan_items", "plan_notes", "plan_documents"] {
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
            sqlx::query_scalar("select name from pragma_table_info('plan_items')")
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
                "insert into tasks (id, project_id, number, key, title, status, priority, created_at, updated_at)
                 values (?, ?, 1, ?, 'task', 'backlog', 'medium', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
            )
            .bind(id)
            .bind(project)
            .bind(id)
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
            sqlx::query("insert into plan_items (plan_id, task_id, position) values ('p1', ?, ?)")
                .bind(task)
                .bind(position)
                .execute(db.pool())
                .await
                .unwrap();
        }

        let count: i64 = sqlx::query_scalar("select count(*) from plan_items where plan_id = 'p1'")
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
    async fn rekeys_documents_created_before_migration_five() {
        let db = fresh_db().await;
        sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 5")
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
        for (id, number, key) in [("d1", 1, "LOG-1"), ("d2", 2, "log-doc-2")] {
            sqlx::query(
                "INSERT INTO documents (id, project_id, number, key, kind, title, created_at, updated_at)
                 VALUES (?, 'log', ?, ?, 'adr', 'ADR', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
            )
            .bind(id)
            .bind(number)
            .bind(key)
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

        db.migrate().await.unwrap();

        let keys: Vec<String> = sqlx::query_scalar("SELECT key FROM documents ORDER BY number")
            .fetch_all(db.pool())
            .await
            .unwrap();
        assert_eq!(keys, vec!["LOG-DOC-1", "log-doc-2"]);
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
    async fn backfills_bad_task_enums_before_adding_checks() {
        let db = fresh_db().await;
        let mut conn = db.pool().acquire().await.unwrap();

        sqlx::query("PRAGMA foreign_keys = OFF")
            .execute(&mut *conn)
            .await
            .unwrap();
        sqlx::query("DROP TABLE tasks")
            .execute(&mut *conn)
            .await
            .unwrap();
        sqlx::query(
            "CREATE TABLE tasks (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects (id),
                number INTEGER NOT NULL,
                title TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL,
                priority TEXT NOT NULL,
                is_epic INTEGER NOT NULL DEFAULT 0,
                epic_id TEXT REFERENCES tasks (id),
                source_file TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                closed_at TEXT,
                closed_reason TEXT,
                scope_id INTEGER REFERENCES scopes (id) ON DELETE SET NULL,
                deleted_at TEXT,
                blocked_from_status TEXT,
                estimate TEXT,
                assignee TEXT,
                due_at TEXT,
                blocked_reason TEXT,
                key TEXT,
                auto_closed INTEGER NOT NULL DEFAULT 0,
                UNIQUE (project_id, number)
            )",
        )
        .execute(&mut *conn)
        .await
        .unwrap();
        for statement in [
            "CREATE INDEX idx_tasks_deleted ON tasks (deleted_at)",
            "CREATE INDEX idx_tasks_epic ON tasks (epic_id)",
            "CREATE UNIQUE INDEX idx_tasks_key ON tasks (key)",
            "CREATE INDEX idx_tasks_project ON tasks (project_id)",
            "CREATE INDEX idx_tasks_scope ON tasks (scope_id)",
            "CREATE INDEX idx_tasks_status ON tasks (status)",
            "CREATE INDEX idx_tasks_updated ON tasks (updated_at)",
            "INSERT INTO projects (id, prefix, name, created_at) VALUES ('log', 'LOG', 'Log', '2026-01-01T00:00:00.000Z')",
        ] {
            sqlx::query(statement).execute(&mut *conn).await.unwrap();
        }
        for (id, key, number, status, priority, blocked_from, epic) in [
            (
                "t1",
                "LOG-1",
                1,
                "bogus",
                "ultra",
                Some("weird"),
                None::<&str>,
            ),
            ("t2", "LOG-2", 2, "open", "high", None::<&str>, None::<&str>),
            ("t3", "LOG-3", 3, "backlog", "low", None::<&str>, Some("t1")),
        ] {
            sqlx::query(
                "INSERT INTO tasks (id, project_id, number, key, title, status, priority, blocked_from_status, epic_id, created_at, updated_at)
                 VALUES (?, 'log', ?, ?, 'Task', ?, ?, ?, ?, '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
            )
            .bind(id)
            .bind(number)
            .bind(key)
            .bind(status)
            .bind(priority)
            .bind(blocked_from)
            .bind(epic)
            .execute(&mut *conn)
            .await
            .unwrap();
        }
        sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 9")
            .execute(&mut *conn)
            .await
            .unwrap();
        drop(conn);

        db.migrate().await.unwrap();

        let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
            "SELECT status, priority, blocked_from_status FROM tasks WHERE key IN ('LOG-1', 'LOG-2', 'LOG-3') ORDER BY key",
        )
        .fetch_all(db.pool())
        .await
        .unwrap();
        assert_eq!(
            rows,
            vec![
                ("backlog".into(), "low".into(), Some("backlog".into())),
                ("open".into(), "high".into(), None),
                ("backlog".into(), "low".into(), None),
            ]
        );
        let epic: Option<String> =
            sqlx::query_scalar("SELECT epic_id FROM tasks WHERE key = 'LOG-3'")
                .fetch_one(db.pool())
                .await
                .unwrap();
        assert_eq!(epic.as_deref(), Some("t1"));
        assert!(
            sqlx::query("PRAGMA foreign_key_check")
                .fetch_all(db.pool())
                .await
                .unwrap()
                .is_empty()
        );

        let invalid = sqlx::query(
            "INSERT INTO tasks (id, project_id, number, key, title, status, priority, created_at, updated_at)
             VALUES ('t4', 'log', 4, 'LOG-4', 'Bad', 'bogus', 'low', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .execute(db.pool())
        .await
        .unwrap_err();
        assert!(
            invalid.to_string().contains("CHECK constraint failed"),
            "unexpected error: {invalid}"
        );
        sqlx::query(
            "INSERT INTO tasks (id, project_id, number, key, title, status, priority, created_at, updated_at)
             VALUES ('t5', 'log', 5, 'LOG-5', 'Good', 'in-progress', 'critical', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
        )
        .execute(db.pool())
        .await
        .unwrap();
    }
}
