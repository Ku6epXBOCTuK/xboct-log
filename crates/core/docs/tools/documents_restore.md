Restore a soft-deleted document by document_id (internal id or 'PREFIX-DOC-NNN'
key) with its links and revisions. Find deleted documents with documents_list
{deleted_only: true} or documents_deleted_list. Returns: the restored document
with deleted_at cleared.
