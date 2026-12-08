Get multiple tasks by their IDs in a single call. Each id must use the full
'PREFIX-NUMBER' form (e.g. 'LOG-82'); a bare number is rejected because it is
unique only inside a project. Returns: {items, missing} - items follow the
requested order and carry the task fields, missing lists ids that do not exist,
are soft-deleted or malformed. Every returned task keeps plan_ids and adds
plan_names ({id, name}) for readable plan references. Use this instead of
calling tasks_get in a loop.
