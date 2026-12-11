List tasks with filters (project, status, unfinished, priority, estimate,
assignee, due date, tags, epic, scope, blocked_by, blocks, text query, title,
title_exact, code_path, plan, has_plan), sorting and pagination. Use q to locate
a task by id, title, description, comment, the id of its epic or a tag (e.g.
q='LOG-4', q='porting', q='login form'). Search is ranked and trigram-based: it
finds word forms and typos, combines several terms with OR, and orders matches
by relevance before the chosen sort. Every text term needs at least three
characters; use title or code_path for shorter text, and number_exact or
id_exact for exact numbers and ids. Returns: {items, total, offset, size,
page_size, next_offset} - items is the list of matching tasks, total is the
count of all matching tasks before limit/offset, offset is the page start, size
is the number of tasks actually returned and page_size is the effective size of
the page. Use size for the visible range, never the requested limit. next_offset
is present when more tasks match: repeat the same filters with
offset=next_offset until it disappears. MCP responses are capped at about 24 KB,
so a page may hold fewer items than limit; the response always arrives whole.
limit defaults to 100 (max 1000). Use fields to limit returned columns; the
field names it accepts are listed in the description of the fields parameter,
unknown names are ignored, and id, project_id and number always stay in the
result. By default each task carries short_description (first line, ~120 chars)
instead of the full description. For a whole backlog start with a compact index:
{"fields":["id","title","status","priority","tags","updated_at"],"limit":1000},
follow next_offset, then call tasks_get for the few tasks that need full text.
To skim descriptions across many tasks add description_chars (1..=2000) - it
takes that many characters from the whole description with Markdown stripped,
not just the first line - and include short_description in fields.
include_description returns the full text and omits short_description; it
overflows beyond a few tasks, so prefer tasks_get for one task. include_project
attaches project names, include_scope attaches scope names, and neither filters;
project_archived filters by project archival; include_deleted also returns
soft-deleted tasks (hidden by default). When plan_id is given without an
explicit status filter, tasks with status done or cancelled are hidden so the
query returns the next unfinished plan item; pass unfinished: false to include
them, or status: ['done'] to find them. The task id is the {{rule:task-id}}
Number is the per-project sequence number (e.g. 82). project_id accepts one id
or a list of ids; exclude_project_id drops the given projects (use it for 'every
project except X'). The epic filter accepts a full epic id (e.g. 'LOG-5') or a
list of them; scope_id likewise takes one scope id or a list, and null matches
tasks without that link. has_epic and has_scope filter by the presence of an
epic or a scope. plan_id accepts an id from plans_list and matches tasks in that
plan; has_plan filters by the presence of any plan. Use plans_items_list
{plan_id} for the execution order. plan_ids on a task is read-only: use
plans_items_add/remove to change membership. Set include_plan_names to attach
plan_names (id + name) to each task, or request the plan_names field; tasks_get
always includes them. The estimate filter takes one size or a list of them ('S',
'M', 'L'); tasks without an estimate are not matched. The assignee filter takes
one name or a list of them and matches case-insensitively; tasks without an
assignee are not matched. The due_before and due_after filters take a date
(YYYY-MM-DD) and select the tasks due before it or on and after it; tasks
without a due date are not matched, so the two together give a due window. sort
accepts updated_at, created_at, closed_at, priority, number and title. The
blocked_by filter returns tasks whose blocked_by list contains the given task,
the blocks filter returns tasks whose blocks list contains the given task. The
code_path filter matches the code reference path of a task partially and
case-insensitively; tasks without one are excluded. Every task carries
blocked_by (tasks that block me) and blocks (tasks I block) as id lists.
