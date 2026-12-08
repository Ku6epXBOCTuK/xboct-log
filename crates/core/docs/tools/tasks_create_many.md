Create several tasks in one call. Each item is created independently and the
response reports ok/error per item; a failing item does not cancel the others.
Items are created in the given order, so task numbers are allocated
sequentially. Each item needs its own project_id and title and accepts the same
fields as tasks_create, including epic_id as a full epic id of the item's
project. Example:
{"items":[{"project_id":"brul","title":"...","epic_id":"BRUL-276"}]}. A
top-level project_id is not accepted. Repeating the same call within the
idempotency window returns the stored result for each unchanged item and creates
no new tasks; use force to create a new batch. Each successful item has replayed
set to true when its result came from a previous call. Returns:
{{rule:batch-result}}, where index is the position in the request list and id is
the id of the created task (null for a failed item). Each successful item also
has replayed set to true when its result came from a previous call. changes is
empty for a created task, released is empty when nothing was released. Every
item carries its own warnings array. Tags are a closed dictionary here as well:
{{rule:tags}} An unknown tag fails that item and leaves the others untouched.
{{rule:plan-names}}
