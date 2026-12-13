The whole tag dictionary including the archived tags and the tags no task
carries, with usage counts. Counts soft-deleted tasks out. Archived tags stay on
the tasks that already carry them; using the name again restores them. `active`
counts open, in-progress and blocked tasks, `backlog` counts the backlog ones.
Returns: {items, total}, where each item is {name, archived, created_at, count,
active, backlog}.
