Get a single project by project_id (the generated id), including task counts by
status: task_counts counts non-epic tasks, epic_counts counts epics.
scope_counts lists the project's scopes with their task and epic totals.
Returns: the project - {id, slug, name, prefix, repo, created_at, archived_at,
task_counts, epic_counts} with task_counts, epic_counts and scope_counts. id is
the immutable address; slug changes on rename and is not an address; prefix is
the namespace of task keys such as LOG-42.
