Patch a plan's key, name, description or status by plan_id (short key 'PL-1' or
UUID); pass fields next to plan_id or in a nested patch object. key must be a
unique 'PL-NUMBER' id (e.g. 'PL-1'); a taken key is a conflict. status is manual
and never derived from the tasks in the plan. Pass expected_updated_at (the
current updated_at) to reject a stale edit with a conflict. Returns: the updated
plan.
