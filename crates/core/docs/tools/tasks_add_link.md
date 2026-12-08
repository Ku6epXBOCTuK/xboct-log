Add a typed link between two tasks. link_type 'relates_to' marks the tasks as
related (symmetric: visible from both, one record is stored) and does not gate
completion: use it only when both tasks can close independently. If one task
cannot close until the other lands, use tasks_add_blocker instead (for example,
a library fix blocking an e2e check in another project); 'duplicates' marks
`task_id` as a duplicate of `target` (directed). Both ids use the full task id
form 'PREFIX-NUMBER'; the target may live in another project. A task cannot
relate to or duplicate itself, duplicate cycles are rejected. Returns: the
updated source task - {id, project_id, number, title, description, status,
priority, is_epic, epic_id, scope_id, source_file, tags, estimate, assignee,
due_at, attachments_count, created_at, updated_at, closed_at, closed_reason,
blocked_reason, deleted_at, project_name, scope_name, short_description,
blocked_by, blocks, relates_to, duplicates, duplicated_by, children_counts,
plan_ids, plan_names} with a changes array describing the link.
