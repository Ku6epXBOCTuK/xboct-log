Get a single task by task_id. The task_id must use the full 'PREFIX-NUMBER' form
(e.g. 'LOG-82'); a bare number is rejected because it is unique only inside a
project. Returns: the task itself - {id, project_id, number, title, description,
status, priority, is_epic, epic_id, scope_id, source_file, tags, estimate,
assignee, due_at, attachments_count, created_at, updated_at, closed_at,
closed_reason, blocked_reason, deleted_at, project_name, scope_name,
short_description, blocked_by, blocks, relates_to, duplicates, duplicated_by,
children_counts, plan_ids, plan_names}. plan_names carries readable {id, name}
references from tasks_get; plan_ids stays as the bare UUID list. For a task with
is_epic=true the result also carries children_counts: the number of its child
tasks per status (backlog, open, in-progress, blocked, done, cancelled) plus
their total.
