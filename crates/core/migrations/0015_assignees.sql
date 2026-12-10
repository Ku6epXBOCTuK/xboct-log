-- no-transaction
PRAGMA foreign_keys = OFF;
BEGIN IMMEDIATE;

CREATE TABLE assignees (
	name       TEXT PRIMARY KEY,
	created_at TEXT NOT NULL
);

INSERT INTO assignees (name, created_at)
SELECT trim(assignee), strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
FROM tasks
WHERE assignee IS NOT NULL AND trim(assignee) <> ''
GROUP BY ULOWER(trim(assignee));

CREATE UNIQUE INDEX idx_assignees_name_nocase ON assignees (ULOWER(name));

CREATE TABLE tasks_new (
	id          TEXT PRIMARY KEY,
	project_id  TEXT NOT NULL REFERENCES projects (id),
	number      INTEGER NOT NULL,
	title       TEXT NOT NULL,
	description TEXT NOT NULL DEFAULT '',
	status      TEXT NOT NULL CHECK (status IN ('backlog', 'open', 'in-progress', 'blocked', 'done', 'cancelled')),
	priority    TEXT NOT NULL CHECK (priority IN ('low', 'medium', 'high', 'critical')),
	is_epic     INTEGER NOT NULL DEFAULT 0,
	epic_id     TEXT REFERENCES tasks (id),
	source_file TEXT,
	created_at  TEXT NOT NULL,
	updated_at  TEXT NOT NULL,
	closed_at   TEXT,
	closed_reason TEXT,
	scope_id INTEGER REFERENCES scopes (id) ON DELETE SET NULL,
	deleted_at TEXT,
	blocked_from_status TEXT CHECK (blocked_from_status IN ('backlog', 'open', 'in-progress', 'blocked', 'done', 'cancelled')),
	estimate TEXT,
	assignee TEXT REFERENCES assignees (name) ON UPDATE CASCADE ON DELETE SET NULL,
	due_at TEXT,
	blocked_reason TEXT,
	auto_closed INTEGER NOT NULL DEFAULT 0,
	UNIQUE (project_id, number)
);

INSERT INTO tasks_new (
	id, project_id, number, title, description, status, priority, is_epic, epic_id,
	source_file, created_at, updated_at, closed_at, closed_reason, scope_id, deleted_at,
	blocked_from_status, estimate, assignee, due_at, blocked_reason, auto_closed
)
SELECT
	id, project_id, number, title, description, status, priority, is_epic, epic_id,
	source_file, created_at, updated_at, closed_at, closed_reason, scope_id, deleted_at,
	blocked_from_status, estimate,
	(SELECT assignees.name FROM assignees WHERE ULOWER(assignees.name) = ULOWER(trim(tasks.assignee))),
	due_at, blocked_reason, auto_closed
FROM tasks;

DROP VIEW plan_members;
DROP VIEW task_keys;

DROP TABLE tasks;
ALTER TABLE tasks_new RENAME TO tasks;

CREATE INDEX idx_tasks_deleted ON tasks (deleted_at);
CREATE INDEX idx_tasks_epic ON tasks (epic_id);
CREATE INDEX idx_tasks_project ON tasks (project_id);
CREATE INDEX idx_tasks_scope ON tasks (scope_id);
CREATE INDEX idx_tasks_status ON tasks (status);
CREATE INDEX idx_tasks_updated ON tasks (updated_at);

CREATE VIEW task_keys AS
SELECT t.id AS task_id, p.prefix || '-' || t.number AS key, t.deleted_at
FROM tasks t JOIN projects p ON p.id = t.project_id;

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

COMMIT;
PRAGMA foreign_keys = ON;
