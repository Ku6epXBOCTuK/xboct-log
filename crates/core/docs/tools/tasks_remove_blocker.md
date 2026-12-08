Remove a blocking link that was recorded by mistake: the task `task_id` is no
longer blocked by the task `blocked_by`. Both ids use the full task id form
'PREFIX-NUMBER'. A closed blocker and a task that already left status 'blocked'
are not reasons to remove the link: it is the history of the wait and must stay
in blocked_by. If no open blocker remains, the blocked task leaves status
'blocked' and returns to the status it had before it was blocked ('open' when
that status is unknown); downstream tasks are released in a cascade and listed
in released. Returns: the updated blocked task - {id, project_id, number, title,
description, status, priority, is_epic, epic_id, scope_id, source_file, tags,
estimate, assignee, due_at, attachments_count, created_at, updated_at,
closed_at, closed_reason, blocked_reason, deleted_at, project_name, scope_name,
short_description, blocked_by, blocks, relates_to, duplicates, duplicated_by,
children_counts, plan_ids, plan_names} with a changes array describing the link
and the status release and a released array listing cascaded status changes of
downstream tasks.
