Export the MCP tool-call log as newline-delimited JSON, one call per line,
oldest first. Accepts the same filters as request_log_list; limit defaults to
10000 (max 10000) and offset skips rows. Long text fields are omitted the same
way. Returns: {content, count} - content is the JSONL text, count is the number
of lines.
