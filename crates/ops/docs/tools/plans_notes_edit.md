Replace the body of a plan note by note_id. The previous text is kept in
text_revisions. Pass expected_edited_at (the current edited_at, or created_at
before the first edit) to reject a stale edit with a conflict. Returns: the
updated note with edited_at set.
