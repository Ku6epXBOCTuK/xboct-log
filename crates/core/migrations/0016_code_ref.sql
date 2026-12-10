ALTER TABLE tasks ADD COLUMN code_path TEXT;
ALTER TABLE tasks ADD COLUMN code_symbol TEXT;
ALTER TABLE tasks DROP COLUMN source_file;

CREATE TRIGGER trg_tasks_code_ref_insert
BEFORE INSERT ON tasks
WHEN NEW.code_symbol IS NOT NULL AND NEW.code_path IS NULL
BEGIN
	SELECT RAISE(ABORT, 'code_symbol requires code_path');
END;

CREATE TRIGGER trg_tasks_code_ref_update
BEFORE UPDATE ON tasks
WHEN NEW.code_symbol IS NOT NULL AND NEW.code_path IS NULL
BEGIN
	SELECT RAISE(ABORT, 'code_symbol requires code_path');
END;
