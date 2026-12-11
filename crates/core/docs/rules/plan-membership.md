A plan stores the tasks you add as roots. Its members also include epic children
and blockers, recursively. plans_get counts non-epic members, including closed
tasks. plans_items_list hides epics and closed tasks by default. plans_reorder
takes every member; read the list with plans_items_list {plan_id, include_epics:
true, unfinished: false}.
