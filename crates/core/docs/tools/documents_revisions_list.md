List the earlier body texts of a document by document_id (internal id or
'PREFIX-DOC-NNN' key), newest first, from text_revisions(entity='document').
Returns: {items} - each revision is {id, entity, entity_id, field, body,
created_at}.
