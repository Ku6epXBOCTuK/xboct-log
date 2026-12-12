List the files attached to one task, without the ones deleted. Read-only.
Returns: {items} - every item is {id, task_id, file_name, mime_type, size,
created_at, uri, missing, deleted_at}. The uri of an item is an MCP resource
holding the bytes of the file: read it with resources/read instead of looking
for the file on disk. A file that is gone from the media folder is still listed,
with missing set to true.
