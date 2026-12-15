Export the MCP tool-call log as newline-delimited JSON, one call per line,
oldest first. Accepts the same filters as request_log_list; limit defaults to
10000 (max 10000) and offset skips rows. Each line carries the call context
(source, client, actor, instance_id) with the arguments and error text; base64
attachment payloads are omitted. Do not use this export for seed data; use
data_shape for an anonymized shape. Returns: {content, count} - content is the
JSONL text, count is the number of lines.
