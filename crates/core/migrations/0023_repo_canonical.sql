DROP INDEX IF EXISTS idx_projects_repo;
DROP INDEX IF EXISTS idx_projects_repo_identity;

UPDATE projects SET repo = lower(repo) WHERE repo IS NOT NULL;

CREATE INDEX idx_projects_repo ON projects (repo);

CREATE UNIQUE INDEX idx_projects_repo_identity
    ON projects (repo)
    WHERE repo IS NOT NULL AND repo <> '';
