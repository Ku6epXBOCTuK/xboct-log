Read the aggregate task counts shown by the navigation and the filters: the
number of non-epic tasks per status across every project, and every epic with
children_counts. Read-only. Soft-deleted tasks are not counted. Returns: {tasks,
epics} - tasks is a map of status to count; epics lists every epic as {id,
project_id, title, status, children_counts}, where children_counts is the number
of its child tasks per status plus their total, all zero for an epic without
children. Use it instead of counting a loaded page.
