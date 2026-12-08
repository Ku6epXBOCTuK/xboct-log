Close several tasks in one call. Each item is applied independently and the
response reports ok/error per item; a failing item does not cancel the others.
Every task_id must use the {{rule:task-id}} Returns: {{rule:batch-result}},
where index is the position in the request list and id is the id of the task.
{{rule:plan-names}}
