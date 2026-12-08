Read the log of MCP tool calls, kept for analysing how agents use the tracker.
Every call is recorded, including reads, validation failures and failed
operations. Long text fields (description, comment body, attachment
content_base64) are replaced with <omitted>, other parameters are kept. Filter
by op, status, client, params_hash and the from/to period; paginate with limit
(default 50, max 200) and offset. params_hash is stable for the same tool name
and parameters, so group by it to find repeated calls. Returns: {items, total},
newest first; each item is {ts, client, op, params_hash, params, status,
error_kind, error_message, duration_ms}. The log is kept 30 days by default
(XBOCT_LOG_REQUEST_LOG_KEEP_DAYS).
