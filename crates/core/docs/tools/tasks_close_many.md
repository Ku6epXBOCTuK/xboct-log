Close several tasks in one call. Each item is applied independently and the
response reports ok/error per item; a failing item does not cancel the others.
Every task_id must use the full 'PREFIX-NUMBER' form. Returns: {items,
succeeded, failed} - every item is {index, id, ok, task, changes, released,
warnings} when it worked and {index, id, ok:false, error:{kind, message}} when
it failed, where index is the position in the request list and id is the id of
the task. Every returned task keeps plan_ids and adds plan_names ({id, name})
for readable plan references.
