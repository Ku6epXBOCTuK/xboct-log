use std::collections::{BTreeMap, BTreeSet};

use crate::{PlanId, Result, Sql, TaskKey, TaskOrd};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanOrder {
    keys: Vec<TaskKey>,
    positions: BTreeMap<TaskKey, i64>,
    edges: Vec<(TaskKey, TaskKey)>,
}

impl PlanOrder {
    pub async fn load(mut sql: impl Sql, plan_id: &PlanId) -> Result<Self> {
        let mut conn = sql.conn().await?;
        let members: Vec<(String, Option<i64>)> = sqlx::query_as(
            "SELECT keys.key, positions.position
             FROM plan_members members
             JOIN task_keys keys ON keys.task_id = members.task_id
             LEFT JOIN plan_positions positions
                 ON positions.plan_id = members.plan_id AND positions.task_id = members.task_id
             WHERE members.plan_id = ?",
        )
        .bind(plan_id.as_str())
        .fetch_all(&mut *conn)
        .await?;

        let mut known: BTreeMap<TaskKey, Option<i64>> = BTreeMap::new();
        let mut nodes = BTreeSet::new();
        for (key, position) in members {
            let key = TaskKey::from(key);
            nodes.insert(key.clone());
            known.insert(key, position);
        }

        let children: Vec<(String, String)> = sqlx::query_as(
            "SELECT epic_keys.key, child_keys.key
             FROM tasks children
             JOIN task_keys epic_keys ON epic_keys.task_id = children.epic_id
             JOIN task_keys child_keys ON child_keys.task_id = children.id",
        )
        .fetch_all(&mut *conn)
        .await?;

        let links: Vec<(String, String)> = sqlx::query_as(
            "SELECT blocker.key, blocked.key
             FROM task_links links
             JOIN task_keys blocker ON blocker.task_id = links.source_task_id
             JOIN task_keys blocked ON blocked.task_id = links.target_task_id
             WHERE links.link_type = 'blocks'",
        )
        .fetch_all(&mut *conn)
        .await?;

        let mut edges = Vec::new();
        for (epic, child) in &children {
            edges.push((TaskKey::from(child.clone()), TaskKey::from(epic.clone())));
        }
        for (blocker, blocked) in &links {
            edges.push((
                TaskKey::from(blocker.clone()),
                TaskKey::from(blocked.clone()),
            ));
        }

        let mut sources: BTreeMap<TaskKey, Vec<TaskKey>> = BTreeMap::new();
        for (epic, child) in &children {
            sources
                .entry(TaskKey::from(child.clone()))
                .or_default()
                .push(TaskKey::from(epic.clone()));
        }
        for (blocker, blocked) in &links {
            sources
                .entry(TaskKey::from(blocker.clone()))
                .or_default()
                .push(TaskKey::from(blocked.clone()));
        }
        for _ in 0..nodes.len() {
            let mut changed = false;
            for (target, parents) in &sources {
                if !nodes.contains(target) || known.get(target).is_some_and(Option::is_some) {
                    continue;
                }
                let position = parents
                    .iter()
                    .filter_map(|parent| known.get(parent).copied().flatten())
                    .max()
                    .map(|position| position - 1);
                if let Some(position) = position {
                    known.insert(target.clone(), Some(position));
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let positions: BTreeMap<TaskKey, i64> = known
            .into_iter()
            .map(|(key, position)| (key, position.unwrap_or(0)))
            .collect();

        let mut outgoing: BTreeMap<TaskKey, Vec<TaskKey>> = BTreeMap::new();
        let mut incoming: BTreeMap<TaskKey, usize> = BTreeMap::new();
        for (before, after) in &edges {
            if nodes.contains(before) && nodes.contains(after) {
                outgoing
                    .entry(before.clone())
                    .or_default()
                    .push(after.clone());
                *incoming.entry(after.clone()).or_default() += 1;
            }
        }

        let mut ready: BTreeSet<(i64, TaskOrd)> = nodes
            .iter()
            .filter(|key| incoming.get(*key).copied().unwrap_or(0) == 0)
            .map(|key| {
                (
                    positions.get(key).copied().unwrap_or(0),
                    TaskOrd::new(key.clone()),
                )
            })
            .collect();
        let mut keys = Vec::with_capacity(nodes.len());
        while let Some((_, ord)) = ready.pop_first() {
            let key = ord.into_key();
            if let Some(dependents) = outgoing.get(&key) {
                for dependent in dependents {
                    if let Some(count) = incoming.get_mut(dependent) {
                        *count -= 1;
                        if *count == 0 {
                            ready.insert((
                                positions.get(dependent).copied().unwrap_or(0),
                                TaskOrd::new(dependent.clone()),
                            ));
                        }
                    }
                }
            }
            keys.push(key);
        }

        if keys.len() != nodes.len() {
            let cycle = nodes
                .iter()
                .filter(|key| incoming.get(*key).copied().unwrap_or(0) > 0)
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            return Err(crate::PlansError::BlockingCycle {
                plan_id: plan_id.to_string(),
                cycle,
            }
            .into());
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

    pub fn validate_order(&self, order: &[TaskKey]) -> Result<()> {
        let positions: BTreeMap<&TaskKey, usize> = order
            .iter()
            .enumerate()
            .map(|(index, key)| (key, index))
            .collect();
        for (before, after) in &self.edges {
            if let (Some(first), Some(second)) = (positions.get(before), positions.get(after))
                && first >= second
            {
                return Err(crate::PlansError::OrderConflict {
                    before: before.to_string(),
                    after: after.to_string(),
                }
                .into());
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
