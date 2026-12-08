Link two tasks: the task `task_id` becomes blocked by the task `blocked_by`
(that is the blocker). Both ids use the full task id form 'PREFIX-NUMBER'. The
blocker may live in another project: a fix in a library blocks an e2e check in
the app repository, so the e2e task is `task_id` and the library task is
`blocked_by`. A task cannot block itself and cycles are rejected. When the
blocker is open (status not 'done' or 'cancelled'), the blocked task
automatically enters status 'blocked' and its previous status is saved; tasks
blocked downstream follow in a cascade. An already done or cancelled task is not
reopened. The link is history and stays after the blocker is closed or the task
is released, so never remove it for cleanup. Returns: the updated blocked task -
{id, project_id, number, title, description, status, priority, is_epic, epic_id,
scope_id, source_file, tags, estimate, assignee, due_at, attachments_count,
created_at, updated_at, closed_at, closed_reason, blocked_reason, deleted_at,
project_name, scope_name, short_description, blocked_by, blocks, relates_to,
duplicates, duplicated_by, children_counts, plan_ids, plan_names} with a changes
array describing the link and a released array listing cascaded status changes
of downstream tasks.
