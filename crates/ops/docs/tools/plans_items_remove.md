Remove one root task or epic from a plan by plan_id (short key 'PL-1' or UUID)
and task_id. {{rule:plan-membership}} Removing a root also removes members
reachable only through it. Notes attached to a task stay in the plan. Returns:
the removed item, or null when the plan had no such root.
