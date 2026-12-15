use std::collections::BTreeMap;

use serde::Serialize;

use crate::workspace::projects::{
    INBOX_PROJECT_ID, INBOX_PROJECT_PREFIX, RESERVED_PROJECT_PREFIXES,
};
use crate::{ClosedReason, ConflictReason, LoggedContext, Priority, Status};

pub const APP_NAME: &str = "xboct-log";
pub const BLOCKED_REASON_MAX_LENGTH: usize = 200;
pub const CLIENT_HEADER: &str = "x-xboct-client";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractConstants {
    pub statuses: Vec<&'static str>,
    pub status_ranks: BTreeMap<&'static str, i64>,
    pub active_statuses: Vec<&'static str>,
    pub closed_statuses: Vec<&'static str>,
    pub default_statuses: Vec<&'static str>,
    pub status_by_reason: BTreeMap<&'static str, &'static str>,
    pub conflict_reasons: BTreeMap<&'static str, &'static str>,
    pub priorities: Vec<&'static str>,
    pub priority_ranks: BTreeMap<&'static str, i64>,
    pub inbox_project_id: &'static str,
    pub inbox_project_prefix: &'static str,
    pub reserved_project_prefixes: Vec<&'static str>,
    pub blocked_reason_max_length: usize,
    pub client_header: &'static str,
    pub context_fields: Vec<&'static str>,
}

pub fn contract_constants() -> ContractConstants {
    ContractConstants {
        statuses: Status::ALL.into_iter().map(Status::as_str).collect(),
        status_ranks: Status::ALL
            .into_iter()
            .map(|status| (status.as_str(), status.rank()))
            .collect(),
        active_statuses: Status::ACTIVE.into_iter().map(Status::as_str).collect(),
        closed_statuses: Status::CLOSED.into_iter().map(Status::as_str).collect(),
        default_statuses: std::iter::once(Status::Backlog)
            .chain(Status::ACTIVE)
            .map(Status::as_str)
            .collect(),
        status_by_reason: ClosedReason::ALL
            .into_iter()
            .map(|reason| (reason.as_str(), reason.status().as_str()))
            .collect(),
        conflict_reasons: ConflictReason::ALL
            .into_iter()
            .map(|reason| (reason.key(), reason.as_str()))
            .collect(),
        priorities: Priority::ALL.into_iter().map(Priority::as_str).collect(),
        priority_ranks: Priority::ALL
            .into_iter()
            .map(|priority| (priority.as_str(), priority.rank()))
            .collect(),
        inbox_project_id: INBOX_PROJECT_ID,
        inbox_project_prefix: INBOX_PROJECT_PREFIX,
        reserved_project_prefixes: RESERVED_PROJECT_PREFIXES.to_vec(),
        blocked_reason_max_length: BLOCKED_REASON_MAX_LENGTH,
        client_header: CLIENT_HEADER,
        context_fields: LoggedContext::FIELDS.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_groups_cover_all_statuses_without_overlap() {
        let constants = contract_constants();
        let mut grouped = constants.default_statuses.clone();
        grouped.extend(constants.closed_statuses.iter().copied());
        grouped.sort_unstable();
        let mut all = constants.statuses.clone();
        all.sort_unstable();
        assert_eq!(grouped, all);
    }

    #[test]
    fn closed_reasons_map_only_to_closed_statuses() {
        let constants = contract_constants();
        for status in constants.status_by_reason.values() {
            assert!(
                constants.closed_statuses.contains(status),
                "{status} is not closed"
            );
        }
    }

    #[test]
    fn conflict_reasons_publish_their_wire_values() {
        let constants = contract_constants();
        assert_eq!(constants.conflict_reasons["StaleVersion"], "stale_version");
    }
}
