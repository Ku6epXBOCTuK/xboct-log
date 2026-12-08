Get multiple tasks by their IDs in a single call. Each id must use the
{{rule:task-id}} Returns: {items, missing} - items follow the requested order
and carry the task fields, missing lists ids that do not exist, are soft-deleted
or malformed. {{rule:plan-names}} Use this instead of calling tasks_get in a
loop.
