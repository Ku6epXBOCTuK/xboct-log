use crate::Sql;
use crate::error::Result;

const TASK_READ: &str = "SELECT COALESCE((SELECT last_number FROM task_number_high_water WHERE project_id = ?), 0), COALESCE((SELECT MAX(number) FROM tasks WHERE project_id = ?), 0)";
const TASK_WRITE: &str = "INSERT INTO task_number_high_water (project_id, last_number) VALUES (?, ?) ON CONFLICT (project_id) DO UPDATE SET last_number = excluded.last_number";

const DOCUMENT_READ: &str = "SELECT COALESCE((SELECT last_number FROM document_number_high_water WHERE project_id = ?), 0), COALESCE((SELECT MAX(number) FROM documents WHERE project_id = ?), 0)";
const DOCUMENT_WRITE: &str = "INSERT INTO document_number_high_water (project_id, last_number) VALUES (?, ?) ON CONFLICT (project_id) DO UPDATE SET last_number = excluded.last_number";

const PLAN_READ: &str = "SELECT COALESCE((SELECT last_number FROM plan_number_high_water WHERE singleton = 1), 0), COALESCE((SELECT MAX(number) FROM plan_keys), 0)";
const PLAN_WRITE: &str = "INSERT INTO plan_number_high_water (singleton, last_number) VALUES (1, ?) ON CONFLICT (singleton) DO UPDATE SET last_number = MAX(last_number, excluded.last_number)";

pub enum NumberSequence<'a> {
    Task(&'a str),
    Document(&'a str),
    Plan,
}

pub async fn allocate_number_tx(mut sql: impl Sql, seq: NumberSequence<'_>) -> Result<i64> {
    let mut conn = sql.conn().await?;
    let (high, used): (i64, i64) = match seq {
        NumberSequence::Task(project_id) => {
            sqlx::query_as(TASK_READ)
                .bind(project_id)
                .bind(project_id)
                .fetch_one(&mut *conn)
                .await?
        }
        NumberSequence::Document(project_id) => {
            sqlx::query_as(DOCUMENT_READ)
                .bind(project_id)
                .bind(project_id)
                .fetch_one(&mut *conn)
                .await?
        }
        NumberSequence::Plan => sqlx::query_as(PLAN_READ).fetch_one(&mut *conn).await?,
    };

    let next = high.max(used) + 1;
    bump_number_tx(&mut *conn, seq, next).await?;
    Ok(next)
}

pub async fn bump_number_tx(mut sql: impl Sql, seq: NumberSequence<'_>, number: i64) -> Result<()> {
    let mut conn = sql.conn().await?;
    match seq {
        NumberSequence::Task(project_id) => {
            sqlx::query(TASK_WRITE)
                .bind(project_id)
                .bind(number)
                .execute(&mut *conn)
                .await?;
        }
        NumberSequence::Document(project_id) => {
            sqlx::query(DOCUMENT_WRITE)
                .bind(project_id)
                .bind(number)
                .execute(&mut *conn)
                .await?;
        }
        NumberSequence::Plan => {
            sqlx::query(PLAN_WRITE)
                .bind(number)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}
