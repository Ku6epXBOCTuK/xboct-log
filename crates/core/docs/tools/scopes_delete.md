Delete a scope by scope_id; its tasks lose the scope assignment. Pass dry_run:
true to preview the deletion - it returns the scope and the ids of the tasks and
epics that would lose it, and changes nothing. Returns: {scope, task_ids,
epic_ids, dry_run} - the deleted scope and the ids of the tasks and epics that
lost it; with dry_run the same report without changing anything.
