List all plans across every project: a plan has no project_id and its items may
come from any project. Each item carries tasks_count (all non-epic plan members,
including done and cancelled) and closed_tasks_count (non-epic members with
status done or cancelled). Soft-deleted plans are hidden unless include_deleted
is true; deleted_only returns only soft-deleted plans. Pass status ('backlog',
'active', 'done' or 'cancelled', one value or a list) to keep only matching
plans. Pass q to keep only plans whose name or short key contains the text,
case-insensitively (e.g. q='roadmap', q='PL-1'); whitespace-only q is ignored.
Returns: {items} - sorted by name. Use plans_items_list {plan_id} to read the
plan's tasks in execution order; tasks_list {plan_id} filters tasks by plan. Its
notes are in plans_notes_list and its document links in plans_documents_list.
