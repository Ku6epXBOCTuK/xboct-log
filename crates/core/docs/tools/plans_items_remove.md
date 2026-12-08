Remove a task or epic from a plan by plan_id (short key 'PL-1' or UUID) and
task_id. Notes attached to that task stay in the plan and return if the item is
added again. Returns: the removed item, or null when the plan had no such item.
