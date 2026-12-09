Get one plan by plan_id (short key 'PL-1' or UUID) with tasks_count and
closed_tasks_count. tasks_count counts all non-epic members of the plan,
including done and cancelled. closed_tasks_count counts non-epic members with
status done or cancelled. Membership is derived from the plan roots: children of
epics and blockers of plan tasks are members too. Use plans_items_list to read
the execution order; it excludes epics and hides done and cancelled by default.
Its notes are in plans_notes_list and its document links in
plans_documents_list. Returns: the plan - {id, name, description, status,
created_at, updated_at, closed_at, deleted_at, tasks_count, closed_tasks_count}.
