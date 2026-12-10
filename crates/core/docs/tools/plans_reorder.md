Set the order of all plan members. Pass {plan_id, task_ids: [...]}. task_ids
must list every member exactly once, including epics. An epic must come after
all its children, and a blocker before the task it blocks. Rejects an incomplete
list, a duplicate, a key that is not a member, or an order that conflicts with
epic or blocking links, and changes nothing in that case. Idempotent. Returns:
{items} - the current members in execution order, with positions in steps of 1024.
