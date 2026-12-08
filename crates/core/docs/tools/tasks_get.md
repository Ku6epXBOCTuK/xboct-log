Get a single task by task_id. The task_id must use the {{rule:task-id}} Returns:
the task itself - {{rule:task-fields}}. plan_names carries readable {id, name}
references from tasks_get; plan_ids stays as the bare UUID list. For a task with
is_epic=true the result also carries children_counts: the number of its child
tasks per status (backlog, open, in-progress, blocked, done, cancelled) plus
their total.
