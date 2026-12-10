Update fields of an existing task by task_id. Pass the fields to change next to
task_id (e.g. {task_id: 'LOG-87', status: 'in-progress'}); a nested patch object
{task_id, patch: {status}} is accepted too. The description:
{{rule:markdown-body}} The task_id must use the {{rule:task-id}} epic_id accepts
a full epic id (e.g. 'LOG-5') of the task's current project, scope takes the
name of a scope of that project (case-insensitive; scope_id takes the id) and
scope: null clears it, estimate takes the size of the task (allowed values are
in the tool schema) or null to clear it, assignee takes the name of the
responsible person or null to clear it, due_at takes the due date (YYYY-MM-DD)
or null to clear it, and blocked_reason is one line of free text explaining a
block outside the tracker, allowed only on a blocked task; leaving status
'blocked' clears it. closed_reason records why a task was closed: it must map to
status 'done' ('fixed') or 'cancelled' (every other reason); when status is
omitted the reason sets it, and null clears the reason. Reopening clears both
closed_at and closed_reason, and a status change to a closed state without
closed_reason clears an old reason. A task with open blockers cannot be moved to
a non-'blocked', non-closed status: the error names the task and its open
blocked_by ids and tells to finish them first with tasks_close (reason fixed) or
tasks_update status 'done'. Reopening from 'done' or 'cancelled' is allowed and
re-blocks the task if blockers remain. Closing or reopening a blocker releases
or re-blocks every downstream task in a cascade; those status changes are listed
in released. The call must name at least one field with a value: no field, a
field set to undefined, an unknown field or an epic id that does not exist is an
error, the task is left untouched. code_path and code_symbol: {{rule:code-ref}}
Returns: the updated task - {{rule:task-fields}} with a changes array and a
warnings array, which is not empty when the task is blocked with neither a
blocker task nor a blocked_reason, or when an epic is closed while some of its
subtasks are still open. Closing the last open subtask of an epic closes the
epic itself with reason 'fixed' and returns it in closed_epic; reopening a
subtask of an epic that was closed automatically reopens the epic in open and
returns it in reopened_epic. Tags are a closed dictionary: {{rule:tags}}
