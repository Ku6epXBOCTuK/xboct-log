CREATE TABLE webhook_tokens (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    revoked_at TEXT
);

CREATE UNIQUE INDEX idx_webhook_tokens_active_name ON webhook_tokens (project_id, name)
WHERE revoked_at IS NULL;

CREATE INDEX idx_webhook_tokens_project ON webhook_tokens (project_id);
