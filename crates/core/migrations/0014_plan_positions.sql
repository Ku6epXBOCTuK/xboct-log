CREATE TABLE plan_positions (
    plan_id  TEXT NOT NULL REFERENCES plans (id) ON DELETE CASCADE,
    task_id  TEXT NOT NULL REFERENCES tasks (id),
    position INTEGER NOT NULL,
    is_root  INTEGER NOT NULL DEFAULT 0,
    UNIQUE (plan_id, task_id)
);

INSERT INTO plan_positions (plan_id, task_id, position, is_root)
SELECT plan_id, task_id, position, 1 FROM plan_roots;

CREATE INDEX IF NOT EXISTS idx_plan_positions_plan_position ON plan_positions (plan_id, position);
CREATE INDEX IF NOT EXISTS idx_plan_positions_task ON plan_positions (task_id);

DROP VIEW plan_members;
DROP TABLE plan_roots;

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
        SELECT plan_id, task_id FROM plan_positions WHERE is_root = 1
        UNION
        SELECT members.plan_id, edges.target
        FROM members
        JOIN edges ON edges.source = members.task_id
    )
SELECT DISTINCT plan_id, task_id FROM members;
