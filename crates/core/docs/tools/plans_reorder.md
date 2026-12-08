Set the order of a plan's items: task_ids must list every current item exactly
once, in the new order; tasks and epics from different projects share one
sequence. Rejects a key that no longer resolves after a task move, an incomplete
list or a duplicate, and changes nothing in that case. Idempotent. Returns:
{items} - the reordered items with positions in steps of 1024.
