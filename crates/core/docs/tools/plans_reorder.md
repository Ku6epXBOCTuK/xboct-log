Set the order of a plan's roots: task_ids must list every root exactly once, in
the new order. Children and blockers are ordered from the task graph, not from
this list. Rejects an incomplete list, a duplicate, a key that is not a root, or
an order that conflicts with epic or blocking links, and changes nothing in that
case. Idempotent. Returns: {items} - the current members in execution order,
with the root positions in steps of 1024.
