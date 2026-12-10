CREATE TEMP TABLE repo_conflicts (repo TEXT, projects TEXT);

CREATE TEMP TRIGGER repo_conflict_abort BEFORE INSERT ON repo_conflicts
BEGIN
  SELECT RAISE(ABORT, 'duplicate project repository: ' || NEW.projects || ' share ' || NEW.repo);
END;

INSERT INTO repo_conflicts (repo, projects)
SELECT lower(repo), group_concat(id, ', ')
FROM projects
WHERE repo IS NOT NULL AND repo <> ''
GROUP BY lower(repo)
HAVING count(*) > 1;

DROP TRIGGER repo_conflict_abort;
DROP TABLE repo_conflicts;

CREATE UNIQUE INDEX idx_projects_repo_identity ON projects (repo COLLATE NOCASE)
WHERE repo IS NOT NULL AND repo <> '';
