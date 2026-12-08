Update several tasks in one call. Each item is applied independently and the
response reports ok/error per item; a failing item does not cancel the others.
Every item carries task_id plus the fields to change next to it (e.g. {items:
[{task_id: 'LOG-87', status: 'done'}]}); a nested patch object {task_id, patch:
{...}} is accepted too. Every task_id must use the {{rule:task-id}} Every item
must name at least one field with a value: no field, a field set to undefined,
an unknown field or an epic id that does not exist is an error for that item,
the task is left untouched and the item reports ok:false. An item may pass
closed_reason with status 'done' or 'cancelled'; it must map to that status, and
null clears it. A task with open blockers rejects a non-'blocked', non-closed
status with an error naming the task and its open blocked_by ids and telling to
finish them with tasks_close or tasks_update status 'done'. Returns:
{{rule:batch-result}}, where index is the position in the request list and id is
the id of the task. released lists cascaded status changes of downstream tasks
and is empty when nothing changed. Every successful item carries its own
warnings array. An unknown tag fails that item only. Tags are a closed
dictionary: {{rule:tags}} {{rule:plan-names}}
