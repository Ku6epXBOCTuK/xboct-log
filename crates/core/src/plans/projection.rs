use std::collections::{BTreeMap, BTreeSet};

use crate::{AppError, Db, PlanId, Result, TaskKey};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanOrder {
    keys: Vec<TaskKey>,
    positions: BTreeMap<TaskKey, i64>,
    edges: Vec<(TaskKey, TaskKey)>,
}

impl PlanOrder {
    pub async fn load(db: &Db, plan_id: &PlanId) -> Result<Self> {
        let members: Vec<(String, Option<i64>)> = sqlx::query_as(
            "SELECT keys.key, roots.position
             FROM plan_members members
             JOIN task_keys keys ON keys.task_id = members.task_id
             LEFT JOIN plan_roots roots
                 ON roots.plan_id = members.plan_id AND roots.task_id = members.task_id
             WHERE members.plan_id = ?",
        )
        .bind(plan_id.as_str())
        .fetch_all(db.pool())
        .await?;

        let mut positions = BTreeMap::new();
        let mut nodes = BTreeSet::new();
        for (key, position) in members {
            let key = TaskKey::from(key);
            nodes.insert(key.clone());
            positions.insert(key, position.unwrap_or(0));
        }

        let links: Vec<(String, String)> = sqlx::query_as(
            "SELECT blocker.key, blocked.key
             FROM task_links links
             JOIN task_keys blocker ON blocker.task_id = links.source_task_id
             JOIN task_keys blocked ON blocked.task_id = links.target_task_id
             WHERE links.link_type = 'blocks'",
        )
        .fetch_all(db.pool())
        .await?;

        let epics: Vec<(String, String)> = sqlx::query_as(
            "SELECT epics.key, children_key.key
             FROM tasks children
             JOIN task_keys epics ON epics.task_id = children.epic_id
             JOIN task_keys children_key ON children_key.task_id = children.id",
        )
        .fetch_all(db.pool())
        .await?;

        let mut edges = Vec::new();
        for (epic, child) in epics {
            edges.push((TaskKey::from(epic), TaskKey::from(child)));
        }
        for (blocker, blocked) in &links {
            edges.push((
                TaskKey::from(blocker.clone()),
                TaskKey::from(blocked.clone()),
            ));
        }

        let mut outgoing: BTreeMap<TaskKey, Vec<TaskKey>> = BTreeMap::new();
        let mut incoming: BTreeMap<TaskKey, usize> = BTreeMap::new();
        for (blocker, blocked) in links {
            let blocker = TaskKey::from(blocker);
            let blocked = TaskKey::from(blocked);
            if nodes.contains(&blocker) && nodes.contains(&blocked) {
                outgoing.entry(blocker).or_default().push(blocked.clone());
                *incoming.entry(blocked).or_default() += 1;
            }
        }

        let mut ready: BTreeSet<(i64, TaskKey)> = nodes
            .iter()
            .filter(|key| incoming.get(*key).copied().unwrap_or(0) == 0)
            .map(|key| (positions.get(key).copied().unwrap_or(0), key.clone()))
            .collect();
        let mut keys = Vec::with_capacity(nodes.len());
        while let Some((_, key)) = ready.pop_first() {
            keys.push(key.clone());
            if let Some(dependents) = outgoing.get(&key) {
                for dependent in dependents {
                    if let Some(count) = incoming.get_mut(dependent) {
                        *count -= 1;
                        if *count == 0 {
                            ready.insert((
                                positions.get(dependent).copied().unwrap_or(0),
                                dependent.clone(),
                            ));
                        }
                    }
                }
            }
        }

        if keys.len() != nodes.len() {
            let cycle = nodes
                .iter()
                .filter(|key| incoming.get(*key).copied().unwrap_or(0) > 0)
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            return Err(AppError::validation(format!(
                "plan {plan_id} has a blocking cycle: {cycle}"
            )));
        }

        Ok(Self {
            keys,
            positions,
            edges,
        })
    }

    pub fn keys(&self) -> impl Iterator<Item = &TaskKey> {
        self.keys.iter()
    }

    pub fn validate_root_order(&self, roots: &[TaskKey]) -> Result<()> {
        let positions: BTreeMap<&TaskKey, usize> = roots
            .iter()
            .enumerate()
            .map(|(index, key)| (key, index))
            .collect();
        for (before, after) in &self.edges {
            if let (Some(first), Some(second)) = (positions.get(before), positions.get(after))
                && first >= second
            {
                return Err(AppError::validation(format!(
                    "order of {before} and {after} conflicts with epic or blocking links"
                )));
            }
        }
        Ok(())
    }

    pub fn position(&self, key: &TaskKey) -> i64 {
        self.positions.get(key).copied().unwrap_or(0)
    }

    pub fn into_keys(self) -> Vec<TaskKey> {
        self.keys
    }
}

#[cfg(test)]
mod tests;
