Restore a soft-deleted attachment: it goes back to the task it was attached to,
nothing is copied or moved. Find deleted attachments with
attachments_deleted_list. Fails when the task is deleted (restore the task
first) or when the file is gone from the media folder. Returns: the restored
attachment - {id, task_id, file_name, mime_type, size, created_at, uri, missing,
deleted_at} with deleted_at set to null.
