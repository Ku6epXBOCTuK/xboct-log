Restore a soft-deleted task by task_id: clears deleted_at and the task is back
on the board. Find deleted tasks with tasks_list(include_deleted: true). The
task id must use the {{rule:task-id}} Deleting detaches a task from its epic and
drops its blocker links - restoring does not bring those back, set them again
with tasks_update. Returns: the restored task - {{rule:task-fields}}
