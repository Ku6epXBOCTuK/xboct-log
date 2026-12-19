use std::collections::BTreeMap;

use crate::{Result, Sql};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Backlog,
    Open,
    InProgress,
    Blocked,
    Done,
    Cancelled,
}

impl Status {
    pub const ALL: [Self; 6] = [
        Self::Backlog,
        Self::Open,
        Self::InProgress,
        Self::Blocked,
        Self::Done,
        Self::Cancelled,
    ];

    pub const ACTIVE: [Self; 3] = [Self::Open, Self::InProgress, Self::Blocked];

    pub const CLOSED: [Self; 2] = [Self::Done, Self::Cancelled];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Open => "open",
            Self::InProgress => "in-progress",
            Self::Blocked => "blocked",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn rank(self) -> i64 {
        match self {
            Self::Backlog => 0,
            Self::Open => 1,
            Self::InProgress => 2,
            Self::Blocked => 3,
            Self::Done => 4,
            Self::Cancelled => 5,
        }
    }

    pub fn is_closed(self) -> bool {
        Self::CLOSED.contains(&self)
    }

    pub fn from_db(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
    }

    pub fn parse_db(value: &str, entity: &str) -> Result<Self> {
        Self::from_db(value).ok_or_else(|| {
            crate::UnexpectedError::UnknownStatus {
                entity: entity.to_string(),
                value: value.to_string(),
            }
            .into()
        })
    }
}

pub async fn count_by_status(
    mut sql: impl Sql,
    project_id: Option<&str>,
    is_epic: bool,
) -> Result<BTreeMap<Status, i64>> {
    let mut conn = sql.conn().await?;
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT status, COUNT(*) FROM tasks WHERE deleted_at IS NULL AND is_epic = ?
         AND (? IS NULL OR project_id = ?) GROUP BY status",
    )
    .bind(i64::from(is_epic))
    .bind(project_id)
    .bind(project_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut counts: BTreeMap<Status, i64> = Status::ALL.iter().map(|status| (*status, 0)).collect();
    for (status, count) in rows {
        let status = Status::parse_db(&status, "task status statistics")?;
        counts.insert(status, count);
    }
    Ok(counts)
}

pub async fn count_tasks_by_status(mut sql: impl Sql) -> Result<BTreeMap<Status, i64>> {
    let mut conn = sql.conn().await?;
    count_by_status(&mut *conn, None, false).await
}

#[cfg(test)]
mod tests {
    use super::Status;

    #[test]
    fn closed_statuses_are_done_and_cancelled() {
        for status in Status::CLOSED {
            assert!(status.is_closed(), "{status:?} must be closed");
        }
        for status in [
            Status::Backlog,
            Status::Open,
            Status::InProgress,
            Status::Blocked,
        ] {
            assert!(!status.is_closed(), "{status:?} must be open");
        }
    }

    #[test]
    fn rank_follows_the_declared_status_order() {
        for (rank, status) in Status::ALL.into_iter().enumerate() {
            assert_eq!(status.rank(), i64::try_from(rank).expect("small rank"));
        }
    }

    #[test]
    fn parse_db_rejects_unknown_status_with_context() {
        for status in Status::ALL {
            assert_eq!(
                Status::parse_db(status.as_str(), "task LOG-1").unwrap(),
                status
            );
        }
        let error = Status::parse_db("bogus", "task LOG-1").unwrap_err();
        assert_eq!(error.kind(), crate::AppErrorKind::Unexpected);
        assert!(
            error
                .message()
                .contains("task LOG-1 has unknown status bogus")
        );
    }
}
