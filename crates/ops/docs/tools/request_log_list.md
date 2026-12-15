Read the log of MCP tool calls, kept for analysing how agents use the tracker.
Every call is recorded, including reads, validation failures and failed
operations. Arguments and error text are kept so a call can be reconstructed;
base64 attachment payloads are omitted to keep the log small. The log is
internal diagnostics, not a source for seed data; use data_shape for an
anonymized shape. Filter by op, status, source, client, actor, instance_id,
params_hash and the from/to period; paginate with limit (default 50, max 200)
and offset. params_hash is stable for the same tool name and arguments, so group
by it to find repeated calls. Returns: {items, total}, newest first; each item
is {ts, source, client, actor, instance_id, op, params_hash, params, status,
error_kind, error_message, duration_ms}. instance_id is null for records made
before it was stored. The log is kept 30 days by default
(XBOCT_LOG_REQUEST_LOG_KEEP_DAYS).
