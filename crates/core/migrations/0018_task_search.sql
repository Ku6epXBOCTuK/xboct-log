CREATE VIRTUAL TABLE task_search_fts USING fts5(body, tokenize = 'trigram');

CREATE VIEW task_search_docs AS
SELECT tasks.rowid AS rowid,
       ULOWER(
           tasks.title || char(10) || tasks.description || char(10) ||
           COALESCE((SELECT key FROM task_keys WHERE task_id = tasks.id), '') || char(10) ||
           COALESCE((SELECT key FROM task_keys WHERE task_id = tasks.epic_id), '') || char(10) ||
           COALESCE((
               SELECT group_concat(tag, char(10))
               FROM task_tags
               WHERE task_id = tasks.id
           ), '') || char(10) ||
           COALESCE((
               SELECT group_concat(ULOWER(c.body), char(10))
               FROM task_comments c
               WHERE c.task_id = tasks.id AND c.deleted_at IS NULL
           ), '')
       ) AS body
FROM tasks;

INSERT INTO task_search_fts(rowid, body)
SELECT rowid, body FROM task_search_docs;

CREATE TRIGGER trg_task_search_tasks_ai AFTER INSERT ON tasks BEGIN
    INSERT INTO task_search_fts(rowid, body)
    SELECT rowid, body FROM task_search_docs WHERE rowid = NEW.rowid;
END;

CREATE TRIGGER trg_task_search_tasks_au
AFTER UPDATE OF title, description, epic_id, number, project_id ON tasks BEGIN
    UPDATE task_search_fts
    SET body = (SELECT body FROM task_search_docs WHERE rowid = NEW.rowid)
    WHERE rowid = NEW.rowid;
END;

CREATE TRIGGER trg_task_search_tasks_ad AFTER DELETE ON tasks BEGIN
    DELETE FROM task_search_fts WHERE rowid = OLD.rowid;
END;

CREATE TRIGGER trg_task_search_projects_au AFTER UPDATE OF prefix ON projects BEGIN
    UPDATE task_search_fts
    SET body = (SELECT d.body FROM task_search_docs d WHERE d.rowid = task_search_fts.rowid)
    WHERE rowid IN (SELECT t.rowid FROM tasks t WHERE t.project_id = NEW.id);
END;

CREATE TRIGGER trg_task_search_tags_ai AFTER INSERT ON task_tags BEGIN
    UPDATE task_search_fts
    SET body = (
        SELECT body FROM task_search_docs
        WHERE rowid = (SELECT rowid FROM tasks WHERE id = NEW.task_id)
    )
    WHERE rowid = (SELECT rowid FROM tasks WHERE id = NEW.task_id);
END;

CREATE TRIGGER trg_task_search_tags_ad AFTER DELETE ON task_tags BEGIN
    UPDATE task_search_fts
    SET body = (
        SELECT body FROM task_search_docs
        WHERE rowid = (SELECT rowid FROM tasks WHERE id = OLD.task_id)
    )
    WHERE rowid = (SELECT rowid FROM tasks WHERE id = OLD.task_id);
END;

CREATE TRIGGER trg_task_search_comments_ai AFTER INSERT ON task_comments BEGIN
    UPDATE task_search_fts
    SET body = (
        SELECT body FROM task_search_docs
        WHERE rowid = (SELECT rowid FROM tasks WHERE id = NEW.task_id)
    )
    WHERE rowid = (SELECT rowid FROM tasks WHERE id = NEW.task_id);
END;

CREATE TRIGGER trg_task_search_comments_au
AFTER UPDATE OF body, deleted_at ON task_comments BEGIN
    UPDATE task_search_fts
    SET body = (
        SELECT body FROM task_search_docs
        WHERE rowid = (SELECT rowid FROM tasks WHERE id = NEW.task_id)
    )
    WHERE rowid = (SELECT rowid FROM tasks WHERE id = NEW.task_id);
END;

CREATE TRIGGER trg_task_search_comments_ad AFTER DELETE ON task_comments BEGIN
    UPDATE task_search_fts
    SET body = (
        SELECT body FROM task_search_docs
        WHERE rowid = (SELECT rowid FROM tasks WHERE id = OLD.task_id)
    )
    WHERE rowid = (SELECT rowid FROM tasks WHERE id = OLD.task_id);
END;
