ALTER TABLE plan_items RENAME TO plan_roots;

DROP INDEX IF EXISTS idx_plan_items_plan_position;
DROP INDEX IF EXISTS idx_plan_items_task;
CREATE INDEX IF NOT EXISTS idx_plan_roots_plan_position ON plan_roots (plan_id, position);
CREATE INDEX IF NOT EXISTS idx_plan_roots_task ON plan_roots (task_id);

CREATE VIEW plan_members AS
WITH RECURSIVE
    edges(source, target) AS (
        SELECT epics.id, children.id
        FROM tasks children
        JOIN tasks epics ON epics.id = children.epic_id
        UNION
        SELECT blocked.id, blocker.id
        FROM task_links links
        JOIN tasks blocker ON blocker.id = links.source_task_id
        JOIN tasks blocked ON blocked.id = links.target_task_id
        WHERE links.link_type = 'blocks'
    ),
    members(plan_id, task_id) AS (
        SELECT plan_id, task_id FROM plan_roots
        UNION
        SELECT members.plan_id, edges.target
        FROM members
        JOIN edges ON edges.source = members.task_id
    )
SELECT DISTINCT plan_id, task_id FROM members;
