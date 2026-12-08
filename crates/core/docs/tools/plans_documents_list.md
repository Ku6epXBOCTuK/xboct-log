List the documents linked to a plan by plan_id (short key 'PL-1' or UUID); a
plan is global and may link documents of any project. Accepts the same filters,
sort, fields, include_body, include_deleted, deleted_only, limit and offset
options as documents_list. Returns: {items, total} - by default each item
carries short_body instead of the full body.
