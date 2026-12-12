Links are written through the links array of tasks_create, tasks_update and
tasks_update_many. Each entry carries field (blocked_by, blocks, relates_to,
duplicates or duplicated_by), target (the full id of the other task in the
relation, not the task named by task_id) and action (add or remove). Action add
is the default, so an entry without action keeps the create shape. The link
fields in the returned task are read-only: pass links, not a flat blocked_by or
relates_to field, to the update tools.
