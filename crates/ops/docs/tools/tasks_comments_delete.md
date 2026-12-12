Soft-delete a comment by comment_id, the `id` field of an item from
tasks_comments_list. The comment disappears from the task, but its id and
history stay in the database. Returns: the deleted comment - {id, task_id, body,
created_at, edited_at, deleted_at} with deleted_at set.
