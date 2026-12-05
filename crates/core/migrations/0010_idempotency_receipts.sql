CREATE TABLE IF NOT EXISTS idempotency_receipt (
    op TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    created_at TEXT NOT NULL,
    response TEXT NOT NULL,
    PRIMARY KEY (op, fingerprint)
);

CREATE INDEX IF NOT EXISTS idx_idempotency_receipt_created_at
    ON idempotency_receipt (created_at);
