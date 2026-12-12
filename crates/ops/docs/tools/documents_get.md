Get one document by document_id: either the internal id or its project key
'PREFIX-DOC-NNN' (e.g. 'BRUL-DOC-1'). Keys are case-insensitive and may be
trimmed; bare numbers and task ids are rejected. Returns: {id, project_id,
number, key, kind, title, body, status, source_file, created_at, updated_at,
closed_at, deleted_at}.
