Soft-delete a task by task_id. {{rule:task-id}} Deleting drops the blocker links
of the task and detaches it from its epic, so the affected tasks change as well -
they are listed in released. Returns: {id, deleted_at, changes, released}.
