Add a typed link between two tasks. link_type 'relates_to' marks the tasks as
related (symmetric: visible from both, one record is stored) and does not gate
completion: use it only when both tasks can close independently. If one task
cannot close until the other lands, use tasks_add_blocker instead (for example,
a library fix blocking an e2e check in another project); 'duplicates' marks
`task_id` as a duplicate of `target` (directed). {{rule:task-id}} `target` is
the other task of the relation, not the task named by `task_id`; it may live in
another project. A task cannot relate to or duplicate itself, duplicate cycles
are rejected. Returns: the updated source task - {{rule:task-fields}} with a
changes array describing the link.
