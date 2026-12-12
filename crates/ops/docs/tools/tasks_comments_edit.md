Edit the text of a comment by comment_id, the `id` field of an item from
tasks_comments_list. The body is Markdown and formatting is rendered, as in
tasks_comments_add. The previous text is kept as a revision, so nothing is lost.
Returns: the updated comment - {id, task_id, body, created_at, edited_at,
deleted_at} with edited_at set.
