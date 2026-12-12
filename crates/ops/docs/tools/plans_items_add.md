Add several tasks or epics to a plan in one call. Pass {plan_id, task_ids:
[...]} with full task ids (e.g. 'LOG-42'); the tasks may belong to any project.
A task already in the plan is kept, so the call is idempotent. A later
tasks_move leaves root positions and notes untouched and only changes the
displayed key. {{rule:plan-membership}} Returns: {items} - all current members
in execution order, {key, title, project_id, position}.
