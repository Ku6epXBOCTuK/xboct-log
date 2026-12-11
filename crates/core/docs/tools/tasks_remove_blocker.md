Remove a blocking link that was recorded by mistake: the task `task_id` is no
longer blocked by the task `blocked_by`. Both ids use the {{rule:task-id}} A
closed blocker and a task that already left status 'blocked' are not reasons to
remove the link: it is the history of the wait and must stay in blocked_by. If
no open blocker and no manual reason remain, the blocked task leaves status
'blocked' and returns to the status it had before it was blocked ('open' when
that status is unknown); downstream tasks are released in a cascade and listed
in released. This link never clears blocked_reason; a manual block stays until
cleared explicitly. Returns: the updated blocked task - {{rule:task-fields}}
with a changes array describing the link and the status release and a released
array listing cascaded status changes of downstream tasks.
