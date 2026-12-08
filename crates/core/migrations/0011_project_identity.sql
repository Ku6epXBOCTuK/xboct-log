PRAGMA defer_foreign_keys = ON;

ALTER TABLE projects ADD COLUMN slug TEXT NOT NULL DEFAULT '';

UPDATE projects SET slug = id WHERE slug = '';

CREATE UNIQUE INDEX IF NOT EXISTS idx_projects_slug ON projects (slug COLLATE NOCASE) WHERE slug <> '';

CREATE TEMP TABLE project_id_map (old_id TEXT PRIMARY KEY, new_id TEXT UNIQUE NOT NULL);

INSERT INTO project_id_map (old_id, new_id)
SELECT id, upper(substr(hex(randomblob(4)), 1, 8)) FROM projects WHERE id <> 'inbox';

UPDATE projects SET id = COALESCE((SELECT new_id FROM project_id_map WHERE old_id = projects.id), id);
UPDATE tasks SET project_id = COALESCE((SELECT new_id FROM project_id_map WHERE old_id = tasks.project_id), project_id);
UPDATE scopes SET project_id = COALESCE((SELECT new_id FROM project_id_map WHERE old_id = scopes.project_id), project_id);
UPDATE task_number_high_water SET project_id = COALESCE((SELECT new_id FROM project_id_map WHERE old_id = task_number_high_water.project_id), project_id);
UPDATE documents SET project_id = COALESCE((SELECT new_id FROM project_id_map WHERE old_id = documents.project_id), project_id);
UPDATE document_number_high_water SET project_id = COALESCE((SELECT new_id FROM project_id_map WHERE old_id = document_number_high_water.project_id), project_id);
UPDATE activity SET entity_id = COALESCE((SELECT new_id FROM project_id_map WHERE old_id = activity.entity_id), entity_id) WHERE entity = 'project';

DROP INDEX idx_tasks_key;
DROP INDEX idx_documents_key;

ALTER TABLE tasks DROP COLUMN key;
ALTER TABLE documents DROP COLUMN key;

CREATE VIEW task_keys AS
SELECT t.id AS task_id, p.prefix || '-' || t.number AS key, t.deleted_at
FROM tasks t JOIN projects p ON p.id = t.project_id;

CREATE VIEW document_keys AS
SELECT d.id AS document_id, p.prefix || '-DOC-' || d.number AS key, d.deleted_at
FROM documents d JOIN projects p ON p.id = d.project_id;

DROP TABLE project_id_map;
