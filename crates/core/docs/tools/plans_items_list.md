List the tasks of one plan in execution order. Pass {plan_id}; children of epics
and blockers of plan tasks are included. Epics are hidden by default; pass
include_epics: true to see them and read the full order for plans_reorder. By
default done and cancelled tasks are hidden; pass unfinished: false to include
them. Use limit and offset to page. The first unfinished task is the first item
of plans_items_list {plan_id, limit: 1}; no separate tool is needed to take it.
Returns: the task page - {items, total, offset, size, page_size, next_offset?}.
