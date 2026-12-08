Get one plan by plan_id (short key 'PL-1' or UUID) with tasks_count, epics_count
and closed_tasks_count. tasks_count counts all non-epic plan items, including
done and cancelled. epics_count counts all epic plan items, including done and
cancelled. closed_tasks_count counts non-epic plan items with status done or
cancelled. Soft-deleted tasks are excluded from all three counts. tasks_list
{plan_id, sort: 'plan_position'} returns plan items in order; by default it
hides done and cancelled items, so pass unfinished: false to include closed
items and include_deleted: true for soft-deleted items. Its notes are in
plans_notes_list and its document links in plans_documents_list. Returns: the
plan - {id, name, description, status, created_at, updated_at, closed_at,
deleted_at, tasks_count, epics_count, closed_tasks_count}.
