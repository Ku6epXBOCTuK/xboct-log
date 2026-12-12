Soft-delete one attachment of a task: the file stays in the media folder and the
row keeps its deleted_at, so the attachment can be restored with
attachments_restore for 30 days. It disappears from attachments_list and from
the task right away. The attachment_id is the `id` field of an item from
attachments_list. Returns: the deleted attachment - {id, task_id, file_name,
mime_type, size, created_at, uri, missing, deleted_at} with deleted_at set.
