Restore a soft-deleted plan by plan_id (short key 'PL-1' or UUID) with all its
items, positions, notes and document links. Find deleted plans with plans_list
{deleted_only: true} or plans_deleted_list. Returns: the restored plan with
deleted_at cleared.
