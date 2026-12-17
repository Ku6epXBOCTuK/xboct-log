CREATE TABLE IF NOT EXISTS auth_revision (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    value INTEGER NOT NULL
);

INSERT OR IGNORE INTO auth_revision (id, value) VALUES (1, 0);

CREATE TRIGGER IF NOT EXISTS users_auth_revision_insert
AFTER INSERT ON users
BEGIN
    UPDATE auth_revision SET value = value + 1 WHERE id = 1;
END;

CREATE TRIGGER IF NOT EXISTS users_auth_revision_update
AFTER UPDATE ON users
BEGIN
    UPDATE auth_revision SET value = value + 1 WHERE id = 1;
END;

CREATE TRIGGER IF NOT EXISTS users_auth_revision_delete
AFTER DELETE ON users
BEGIN
    UPDATE auth_revision SET value = value + 1 WHERE id = 1;
END;

CREATE TRIGGER IF NOT EXISTS project_grants_auth_revision_insert
AFTER INSERT ON project_grants
BEGIN
    UPDATE auth_revision SET value = value + 1 WHERE id = 1;
END;

CREATE TRIGGER IF NOT EXISTS project_grants_auth_revision_update
AFTER UPDATE ON project_grants
BEGIN
    UPDATE auth_revision SET value = value + 1 WHERE id = 1;
END;

CREATE TRIGGER IF NOT EXISTS project_grants_auth_revision_delete
AFTER DELETE ON project_grants
BEGIN
    UPDATE auth_revision SET value = value + 1 WHERE id = 1;
END;
