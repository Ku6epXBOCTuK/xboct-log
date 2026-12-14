ALTER TABLE activity ADD COLUMN actor TEXT;
ALTER TABLE request_log ADD COLUMN actor TEXT;

CREATE INDEX IF NOT EXISTS idx_activity_actor ON activity (actor, created_at);
CREATE INDEX IF NOT EXISTS idx_request_log_actor ON request_log (actor, created_at);
