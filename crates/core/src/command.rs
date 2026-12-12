use crate::{ActivityEntry, Entity};

#[derive(Debug)]
pub enum CommandOutcome<T> {
    Query(T),
    Change {
        value: T,
        effects: Vec<ActivityEntry>,
        entities: Vec<Entity>,
    },
}

impl<T> CommandOutcome<T> {
    pub fn plain(value: T) -> Self {
        Self::Query(value)
    }

    pub fn changed(value: T, effects: Vec<ActivityEntry>, entities: Vec<Entity>) -> Self {
        Self::Change {
            value,
            effects,
            entities,
        }
    }

    pub fn task(value: T, effects: Vec<ActivityEntry>) -> Self {
        Self::changed(value, effects, vec![Entity::Tasks])
    }

    pub fn entity(value: T, effects: Vec<ActivityEntry>, entity: Entity) -> Self {
        Self::changed(value, effects, vec![entity])
    }

    pub fn value(&self) -> &T {
        match self {
            Self::Query(value) | Self::Change { value, .. } => value,
        }
    }

    pub fn map<U>(self, transform: impl FnOnce(T) -> U) -> CommandOutcome<U> {
        match self {
            Self::Query(value) => CommandOutcome::Query(transform(value)),
            Self::Change {
                value,
                effects,
                entities,
            } => CommandOutcome::Change {
                value: transform(value),
                effects,
                entities,
            },
        }
    }
}
