List the soft-deleted attachments, newest deletion first. Read-only. Give
task_id to list the deleted attachments of one task only, omit it to list every
deleted attachment. Soft-deleted files are kept for 30 days, then the file and
the row are removed for good. Returns: {items} - every item is {id, task_id,
file_name, mime_type, size, created_at, uri, missing, deleted_at} with
deleted_at set and task_title - the title of the task the file returns to.
