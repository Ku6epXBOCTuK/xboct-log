Read the tags in use: every tag with the number of tasks that carry it and the
number of open ones. Read-only. Use it for counts and filters; for the full
closed dictionary of names that can be assigned see tags_dictionary or the
Active tags list in the tasks_create description. Archived tags are not listed
and cannot be assigned. Accepts the filters project_id and status; soft-deleted
tasks are not counted. Returns: {items, total}, where each item is { tag, count,
active }, most used first. active counts the tasks that are open, in-progress or
blocked: backlog and closed tasks are not counted.
