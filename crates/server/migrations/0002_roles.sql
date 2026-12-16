ALTER TABLE users ADD COLUMN role TEXT NOT NULL DEFAULT 'member' CHECK (role IN ('admin', 'member'));

CREATE TABLE IF NOT EXISTS project_grants (
    user_id TEXT NOT NULL,
    project_id TEXT NOT NULL COLLATE NOCASE,
    role TEXT NOT NULL CHECK (role IN ('read', 'write')),
    PRIMARY KEY (user_id, project_id),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
