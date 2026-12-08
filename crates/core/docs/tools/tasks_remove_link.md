Remove a relates_to or duplicates link between two tasks. Both ids must use the
full 'PREFIX-NUMBER' form. If the link does not exist, returns not_found.
Returns: the updated source task - {id, project_id, number, title, description,
status, priority, is_epic, epic_id, scope_id, source_file, tags, estimate,
assignee, due_at, attachments_count, created_at, updated_at, closed_at,
closed_reason, blocked_reason, deleted_at, project_name, scope_name,
short_description, blocked_by, blocks, relates_to, duplicates, duplicated_by,
children_counts, plan_ids, plan_names} with a changes array describing the
removal.
