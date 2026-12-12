List scopes, each with task_count (active non-epic tasks assigned, i.e.
open/in-progress/blocked), tasks_total (all unfinished and closed non-epic tasks
assigned) and epics_count (non-deleted epics assigned). Pass project_id to limit
to one project; omit it to list scopes across all projects. Returns: {items} -
every item is {id, project_id, name, created_at, task_count, tasks_total,
epics_count}.
