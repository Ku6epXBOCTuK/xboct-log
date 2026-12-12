Set the order of one plan. Pass {plan_id, task_ids: [...]} with every member
exactly once in the new order. {{rule:plan-membership}} An epic must come after
all its children, and a blocker before the task it blocks. Rejects an incomplete
list, a duplicate, a key that is not a member, or an order that conflicts with
epic or blocking links, and changes nothing in that case. Idempotent. Returns:
{items} - all members in execution order, with positions in steps of 1024.
