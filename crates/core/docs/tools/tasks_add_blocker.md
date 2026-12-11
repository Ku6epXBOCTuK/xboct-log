Link two tasks: the task `task_id` becomes blocked by the task `blocked_by`
(that is the blocker). Both ids use the {{rule:task-id}} The blocker may live in
another project: a fix in a library blocks an e2e check in the app repository,
so the e2e task is `task_id` and the library task is `blocked_by`. A task cannot
block itself and cycles are rejected. When the blocker is open (status not
'done' or 'cancelled'), the blocked task automatically enters status 'blocked'
and its previous status is saved; tasks blocked downstream follow in a cascade.
An already done or cancelled task is not reopened. The link is history and stays
after the blocker is closed or the task is released, so never remove it for
cleanup. This link never writes or clears blocked_reason; a task can wait for
both reasons. Returns: the updated blocked task - {{rule:task-fields}} with a
changes array describing the link and a released array listing cascaded status
changes of downstream tasks.
