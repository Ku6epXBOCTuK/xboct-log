-- no-transaction
PRAGMA foreign_keys = OFF;
BEGIN IMMEDIATE;

UPDATE tasks
SET status = 'backlog'
WHERE status IS NULL
   OR status NOT IN ('backlog', 'open', 'in-progress', 'blocked', 'done', 'cancelled');

UPDATE tasks
SET priority = 'low'
WHERE priority IS NULL
   OR priority NOT IN ('low', 'medium', 'high', 'critical');

UPDATE tasks
SET blocked_from_status = 'backlog'
WHERE blocked_from_status IS NOT NULL
  AND blocked_from_status NOT IN ('backlog', 'open', 'in-progress', 'blocked', 'done', 'cancelled');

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
	assignee TEXT,
	due_at TEXT,
	blocked_reason TEXT,
	key TEXT,
	auto_closed INTEGER NOT NULL DEFAULT 0,
	UNIQUE (project_id, number)
);

INSERT INTO tasks_new (
	id, project_id, number, title, description, status, priority, is_epic, epic_id,
	source_file, created_at, updated_at, closed_at, closed_reason, scope_id, deleted_at,
	blocked_from_status, estimate, assignee, due_at, blocked_reason, key, auto_closed
)
SELECT
	id, project_id, number, title, description, status, priority, is_epic, epic_id,
	source_file, created_at, updated_at, closed_at, closed_reason, scope_id, deleted_at,
	blocked_from_status, estimate, assignee, due_at, blocked_reason, key, auto_closed
FROM tasks;

DROP TABLE tasks;
ALTER TABLE tasks_new RENAME TO tasks;

CREATE INDEX idx_tasks_deleted ON tasks (deleted_at);
CREATE INDEX idx_tasks_epic ON tasks (epic_id);
CREATE UNIQUE INDEX idx_tasks_key ON tasks (key);
CREATE INDEX idx_tasks_project ON tasks (project_id);
CREATE INDEX idx_tasks_scope ON tasks (scope_id);
CREATE INDEX idx_tasks_status ON tasks (status);
CREATE INDEX idx_tasks_updated ON tasks (updated_at);

COMMIT;
PRAGMA foreign_keys = ON;
