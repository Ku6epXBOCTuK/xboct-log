Soft-delete a plan note by note_id: it disappears from plans_notes_list but
keeps its id, body and revisions. Find deleted notes with
plans_notes_deleted_list and bring one back with plans_notes_restore. Returns:
the note with deleted_at set.
