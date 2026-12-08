Remove a relates_to or duplicates link between two tasks. Both ids must use the
{{rule:task-id}} If the link does not exist, returns not_found. Returns: the
updated source task - {{rule:task-fields}} with a changes array describing the
removal.
