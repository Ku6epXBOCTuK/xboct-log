Restore a soft-deleted task by task_id: clears deleted_at and the task is back
on the board. Find deleted tasks with tasks_list(include_deleted: true). The
task id must use the full 'PREFIX-NUMBER' form (e.g. 'LOG-82'). Deleting
detaches a task from its epic and drops its blocker links - restoring does not
bring those back, set them again with tasks_update. Returns: the restored task -
{id, project_id, number, title, description, status, priority, is_epic, epic_id,
scope_id, source_file, tags, estimate, assignee, due_at, attachments_count,
created_at, updated_at, closed_at, closed_reason, blocked_reason, deleted_at,
project_name, scope_name, short_description, blocked_by, blocks, relates_to,
duplicates, duplicated_by, children_counts, plan_ids, plan_names}
