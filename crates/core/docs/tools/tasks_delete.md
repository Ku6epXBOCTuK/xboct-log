Soft-delete a task by task_id. The task_id must use the full 'PREFIX-NUMBER'
form (e.g. 'LOG-82'). Deleting drops the blocker links of the task and detaches
it from its epic, so the affected tasks change as well - they are listed in
released. Returns: {id, deleted_at, changes, released}.
