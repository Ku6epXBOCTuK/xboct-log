Add a comment to a task. The task id must use the {{rule:task-id}} The body:
{{rule:markdown-body}} Returns: the created comment - {id, task_id, body,
created_at, edited_at, deleted_at}. Editing a comment later keeps its previous
text as a revision.
