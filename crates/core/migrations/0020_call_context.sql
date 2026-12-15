ALTER TABLE activity ADD COLUMN instance_id TEXT;
ALTER TABLE request_log ADD COLUMN source TEXT;
ALTER TABLE request_log ADD COLUMN instance_id TEXT;

UPDATE request_log SET source = 'mcp' WHERE source IS NULL;

CREATE INDEX IF NOT EXISTS idx_activity_instance_id ON activity (instance_id, created_at);
CREATE INDEX IF NOT EXISTS idx_request_log_source ON request_log (source, created_at);
CREATE INDEX IF NOT EXISTS idx_request_log_instance_id ON request_log (instance_id, created_at);
