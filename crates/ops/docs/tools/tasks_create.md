Create a task. Requires project_id and title; description, status, priority,
estimate, assignee, due_at, blocked_reason, epic, scope, tags are optional. The
description: {{rule:markdown-body}} status defaults to 'backlog', where the task
waits for a later session, even if the work looks small. Pass 'open' only when
you start on it right away, in this same session; 'later' from the user always
means backlog. estimate is the size of the task; allowed values are in the tool
schema. assignee is the person responsible for the task, due_at is its due date
(YYYY-MM-DD). blocked_reason: {{rule:blocked-reason}} epic_id accepts a full
epic id (e.g. 'LOG-5') of the same project. scope is optional: pass the scope
name (e.g. 'site') or its id as scope_id; a task with neither sits outside the
project's scopes, and scopes_create {project_id, name} adds a scope. Tags are
optional. {{rule:tags}} {{rule:code-ref}} attachments takes entries with
filename and content_base64; links takes field and target, where field is one of
blocked_by, blocks, relates_to, duplicates, duplicated_by. The task, its files
and its links are written in one call: a bad file or an unknown target creates
no task and writes no file. A crash after a file is written can leave that file
in the media folder without a task that references it. Use these when the extras
belong to the task; use attachments_add or tasks_add_link later when they do
not. A dependency in prose is not a link. Returns: the created task -
{{rule:task-fields}} with the created attachments, the applied links and a
warnings array.
