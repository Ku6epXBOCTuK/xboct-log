Create a task. Requires project_id and title; description, status, priority,
estimate, assignee, due_at, blocked_reason, epic, scope, tags are optional.
description is Markdown and formatting is rendered: a short log or config in a
fenced block is welcome, source code belongs in the repository. status defaults
to 'backlog', where the task waits for a later session, even if the work looks
small. Pass 'open' only when you start on it right away, in this same session;
'later' from the user always means backlog. estimate is the size of the task;
allowed values are in the tool schema. assignee is the person responsible for
the task, due_at is its due date (YYYY-MM-DD). blocked_reason is one line of
free text explaining a block outside the tracker and is only allowed when status
is 'blocked'. epic_id accepts a full epic id (e.g. 'LOG-5') of the same project.
scope is optional: pass the scope name (e.g. 'site') or its id as scope_id; a
task with neither sits outside the project's scopes, and scopes_create
{project_id, name} adds a scope. Tags are optional too, but they come from a
closed dictionary: the Active tags list in this description and in
tags_dictionary is the whole set, an unknown tag fails with a suggestion, and
tags_create {name} adds a genuinely new name - create it first and retry.
source_file names the document or file the task came from; it is provenance
only, it is never verified and several tasks may share it. If the new task
cannot be closed until another task lands, add that blocker with
tasks_add_blocker in the same batch as creation; prose in the description is not
a dependency. Returns: the created task - {id, project_id, number, title,
description, status, priority, is_epic, epic_id, scope_id, source_file, tags,
estimate, assignee, due_at, attachments_count, created_at, updated_at,
closed_at, closed_reason, blocked_reason, deleted_at, project_name, scope_name,
short_description, blocked_by, blocks, relates_to, duplicates, duplicated_by,
children_counts, plan_ids, plan_names} with a warnings array.
