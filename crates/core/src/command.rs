use crate::{ActivityEntry, Entity};

#[derive(Debug)]
pub struct CommandOutcome<T> {
    pub value: T,
    pub effects: Vec<ActivityEntry>,
    pub entities: Vec<Entity>,
}

impl<T> CommandOutcome<T> {
    pub fn plain(value: T) -> Self {
        Self {
            value,
            effects: Vec::new(),
            entities: Vec::new(),
        }
    }

    pub fn changed(value: T, effects: Vec<ActivityEntry>, entities: Vec<Entity>) -> Self {
        Self {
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

    pub fn map<U>(self, transform: impl FnOnce(T) -> U) -> CommandOutcome<U> {
        CommandOutcome {
            value: transform(self.value),
            effects: self.effects,
            entities: self.entities,
        }
    }
}
