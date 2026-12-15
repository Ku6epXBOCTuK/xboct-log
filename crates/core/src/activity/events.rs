use schemars::JsonSchema;

use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, watch};

use super::{LoggedContext, RequestMeta};
use crate::{AppError, Result};

const CHANNEL_CAPACITY: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Entity {
    Tasks,
    Plans,
    Documents,
    Projects,
    Scopes,
    Tags,
    Comments,
}

impl Entity {
    pub fn as_str(self) -> &'static str {
        match self {
            Entity::Tasks => "tasks",
            Entity::Plans => "plans",
            Entity::Documents => "documents",
            Entity::Projects => "projects",
            Entity::Scopes => "scopes",
            Entity::Tags => "tags",
            Entity::Comments => "comments",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ActivitySource {
    Ui,
    Mcp,
    Cli,
}

impl ActivitySource {
    pub fn as_str(self) -> &'static str {
        match self {
            ActivitySource::Ui => "ui",
            ActivitySource::Mcp => "mcp",
            ActivitySource::Cli => "cli",
        }
    }
}

impl TryFrom<String> for ActivitySource {
    type Error = AppError;

    fn try_from(raw: String) -> Result<Self> {
        match raw.as_str() {
            "ui" => Ok(ActivitySource::Ui),
            "mcp" => Ok(ActivitySource::Mcp),
            "cli" => Ok(ActivitySource::Cli),
            _ => Err(AppError::unexpected(format!(
                "unknown activity source: {raw}"
            ))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChangeEvent {
    pub seq: u64,
    pub entity: Entity,
    pub op: String,
    pub source: ActivitySource,
    pub client: Option<String>,
}

impl ChangeEvent {
    fn from_meta(seq: u64, entity: Entity, op: impl Into<String>, meta: &RequestMeta) -> Self {
        let LoggedContext {
            source,
            client,
            actor: _,
            instance_id: _,
        } = LoggedContext::from(meta);
        Self {
            seq,
            entity,
            op: op.into(),
            source,
            client,
        }
    }
}

#[derive(Debug)]
pub struct Events {
    seq: AtomicU64,
    changes: broadcast::Sender<ChangeEvent>,
    resets: watch::Sender<u64>,
}

impl Events {
    pub fn new() -> Self {
        Self::with_capacity(CHANNEL_CAPACITY)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        let (changes, _) = broadcast::channel(capacity);
        let (resets, _) = watch::channel(0);
        Self {
            seq: AtomicU64::new(0),
            changes,
            resets,
        }
    }

    pub fn current_seq(&self) -> u64 {
        self.seq.load(Ordering::SeqCst)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ChangeEvent> {
        self.changes.subscribe()
    }

    pub fn subscribe_reset(&self) -> watch::Receiver<u64> {
        self.resets.subscribe()
    }

    pub fn subscriber_count(&self) -> usize {
        self.changes.receiver_count()
    }

    pub fn publish_change(&self, entity: Entity, op: impl Into<String>, meta: &RequestMeta) -> u64 {
        let seq = self.seq.fetch_add(1, Ordering::SeqCst) + 1;
        let event = ChangeEvent::from_meta(seq, entity, op, meta);
        let _ = self.changes.send(event);
        seq
    }

    pub fn publish_reset(&self) {
        self.resets.send_modify(|epoch| *epoch += 1);
    }
}

impl Default for Events {
    fn default() -> Self {
        Self::new()
    }
}

pub fn entity_of(op_name: &str) -> Option<Entity> {
    if op_name.starts_with("tasks_comments_") {
        return Some(Entity::Comments);
    }
    match op_name.split('_').next()? {
        "tasks" | "attachments" => Some(Entity::Tasks),
        "plans" => Some(Entity::Plans),
        "documents" => Some(Entity::Documents),
        "projects" => Some(Entity::Projects),
        "scopes" => Some(Entity::Scopes),
        "tags" => Some(Entity::Tags),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(source: ActivitySource, client: Option<&str>) -> RequestMeta {
        RequestMeta::new(
            source,
            client.map(str::to_owned),
            None,
            "test-instance".to_string(),
        )
    }

    #[test]
    fn maps_operations_to_entities_like_the_node_registry() {
        assert_eq!(entity_of("tasks_close"), Some(Entity::Tasks));
        assert_eq!(entity_of("plans_create"), Some(Entity::Plans));
        assert_eq!(entity_of("documents_create"), Some(Entity::Documents));
        assert_eq!(entity_of("tasks_comments_add"), Some(Entity::Comments));
        assert_eq!(entity_of("attachments_add"), Some(Entity::Tasks));
        assert_eq!(entity_of("projects_create"), Some(Entity::Projects));
        assert_eq!(entity_of("scopes_delete"), Some(Entity::Scopes));
        assert_eq!(entity_of("tags_inventory"), Some(Entity::Tags));
        assert_eq!(entity_of("backup_create"), None);
        assert_eq!(entity_of("activity_list"), None);
    }

    #[test]
    fn rejects_an_unknown_source_instead_of_defaulting_it() {
        assert!(ActivitySource::try_from("unknown".to_string()).is_err());
        assert_eq!(
            ActivitySource::try_from("cli".to_string()).unwrap(),
            ActivitySource::Cli
        );
    }

    #[test]
    fn numbers_changes_and_publishes_resets_separately() {
        let events = Events::new();
        assert_eq!(events.current_seq(), 0);
        let mut receiver = events.subscribe();
        assert_eq!(events.subscriber_count(), 1);
        let mut resets = events.subscribe_reset();
        assert!(!resets.has_changed().unwrap());

        let seq = events.publish_change(
            Entity::Tasks,
            "tasks_create",
            &meta(ActivitySource::Ui, None),
        );
        assert_eq!(seq, 1);
        assert_eq!(events.current_seq(), 1);
        assert_eq!(
            receiver.try_recv(),
            Ok(ChangeEvent {
                seq: 1,
                entity: Entity::Tasks,
                op: "tasks_create".into(),
                source: ActivitySource::Ui,
                client: None,
            })
        );
        assert!(!resets.has_changed().unwrap());

        events.publish_reset();
        assert!(resets.has_changed().unwrap());
        assert_eq!(*resets.borrow_and_update(), 1);
        assert!(!resets.has_changed().unwrap());

        let late = events.subscribe_reset();
        assert!(!late.has_changed().unwrap());
        assert_eq!(*late.borrow(), 1);

        drop(receiver);
        assert_eq!(events.subscriber_count(), 0);
        assert_eq!(
            events.publish_change(
                Entity::Projects,
                "projects_update",
                &meta(ActivitySource::Mcp, Some("claude"))
            ),
            2
        );
    }

    #[test]
    fn reports_lag_without_turning_it_into_a_reset() {
        let events = Events::with_capacity(2);
        let mut changes = events.subscribe();
        let mut resets = events.subscribe_reset();

        for _ in 0..3 {
            events.publish_change(
                Entity::Tasks,
                "tasks_create",
                &meta(ActivitySource::Ui, None),
            );
        }

        assert_eq!(
            changes.try_recv(),
            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(1))
        );
        assert_eq!(changes.try_recv().unwrap().seq, 2);
        assert_eq!(changes.try_recv().unwrap().seq, 3);
        assert_eq!(
            changes.try_recv(),
            Err(tokio::sync::broadcast::error::TryRecvError::Empty)
        );
        assert!(!resets.has_changed().unwrap());

        events.publish_reset();
        assert!(resets.has_changed().unwrap());
        assert_eq!(*resets.borrow_and_update(), 1);
    }

    #[test]
    fn serializes_the_event_fields_in_the_node_order() {
        let event = ChangeEvent {
            seq: 7,
            entity: Entity::Comments,
            op: "tasks_comments_add".into(),
            source: ActivitySource::Cli,
            client: None,
        };
        assert_eq!(
            serde_json::to_string(&event).unwrap(),
            r#"{"seq":7,"entity":"comments","op":"tasks_comments_add","source":"cli","client":null}"#
        );
    }
}
