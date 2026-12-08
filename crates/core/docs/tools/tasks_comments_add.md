Add a comment to a task. The task id must use the full 'PREFIX-NUMBER' form
(e.g. 'LOG-82'). The body is Markdown and formatting is rendered: a short log or
config in a fenced block is welcome, source code belongs in the repository.
Returns: the created comment - {id, task_id, body, created_at, edited_at,
deleted_at}. Editing a comment later keeps its previous text as a revision.
