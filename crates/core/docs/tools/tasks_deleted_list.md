List the soft-deleted tasks of the backlog: the ones that were deleted and are
still recoverable. Returns: {items, total, offset, size, page_size,
next_offset}, newest first. A deleted task keeps its id, number, title,
description and tags, but it is missing from every other task list; restore it
with tasks_restore. Every returned task keeps plan_ids and adds plan_names ({id,
name}) for readable plan references. Supports the project_id and q filters and
pagination via limit and offset; size is the number of tasks actually returned
and page_size the effective page size, so use size for the visible range. MCP
responses are capped at about 24 KB. When more tasks match, next_offset is
present and the same call with that offset reads the next page.
