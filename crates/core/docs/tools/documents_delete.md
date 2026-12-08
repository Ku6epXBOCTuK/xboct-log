Soft-delete a document by document_id (internal id or 'PREFIX-DOC-NNN' key). Its
links to plans and revisions are kept, so documents_restore brings it back.
Returns: the deleted document with deleted_at set.
