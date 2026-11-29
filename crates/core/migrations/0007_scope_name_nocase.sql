CREATE UNIQUE INDEX IF NOT EXISTS idx_scopes_project_name_nocase
ON scopes (project_id, ULOWER(name));
