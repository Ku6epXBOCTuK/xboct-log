Soft-delete a plan by plan_id (short key 'PL-1' or UUID). Its items, positions,
notes and document links are kept, so plans_restore brings the whole plan back.
Returns: the deleted plan with deleted_at set.
