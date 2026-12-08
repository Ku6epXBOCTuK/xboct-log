Close a task by task_id with a reason: 'fixed' -> done, 'wontfix' | 'obsolete' |
'duplicate' | 'not-reproduced' -> cancelled. 'not-reproduced' marks a report
that could not be reproduced. The task_id must use the {{rule:task-id}} Closing
a task that blocks others releases them from status 'blocked', including tasks
blocked by them downstream in a cascade - every released task returns to the
status it had before it was blocked ('open' when that status is unknown), and
those tasks are listed in released. The blocking links stay in place as history,
so do not remove them afterwards. Returns: the closed task -
{{rule:task-fields}} with a changes array, a released array and a warnings
array, which is not empty when an epic is closed while some of its subtasks are
still open. Closing the last open subtask of an epic closes the epic itself with
reason 'fixed' and returns it in closed_epic.
