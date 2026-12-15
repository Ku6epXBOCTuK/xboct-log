Read the interaction log of the whole backlog: every recorded change with its
time, source ('ui', 'mcp' or 'cli'), client, actor, instance id, operation,
entity type and id, the list of touched fields and the changes with their old
and new values. An attachment event carries the file name as the value and the
attachment id as ref_id. client is the self-declared name/version of the MCP
client that made the change, null when the client declared none or the change
came from the UI. actor and instance id are null for older records whose call
context was not stored. Supports filters (source, client, actor, instance_id,
op, entity, from, to) and pagination via limit and offset. Returns: {items,
total, ops}, where ops is the list of known operation names.
