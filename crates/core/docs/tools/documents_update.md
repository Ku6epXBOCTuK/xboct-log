Patch a document's kind, title, body, status (draft, accepted, superseded,
archived) or source_file by document_id (internal id or 'PREFIX-DOC-NNN' key);
pass fields next to document_id or in a nested patch object. source_file: null
clears it, an omitted field keeps its value. The previous body is stored in
text_revisions. Pass expected_updated_at (the current updated_at) to reject a
stale edit with a conflict. Returns: the updated document.
