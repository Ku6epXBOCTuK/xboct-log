Remove one root task or epic from a plan by plan_id (short key 'PL-1' or UUID)
and task_id. Removing a root also removes the members it pulled in, unless they
are reachable from another root. Notes attached to a task stay in the plan.
Returns: the removed item, or null when the plan had no such root.
