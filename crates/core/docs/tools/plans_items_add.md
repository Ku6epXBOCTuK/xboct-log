Add several tasks or epics to a plan in one call. Pass {plan_id, task_ids:
[...]} with full task ids (e.g. 'LOG-42'); the tasks may belong to any project.
A task already in the plan is kept, so the call is idempotent. The plan stores
root task ids, so a later tasks_move leaves the roots, their positions and their
notes untouched and only the displayed key changes. Children of an epic and
blockers of plan tasks join the plan automatically; they keep their place when
tasks are added or links change. Returns: {items} - the current plan members in
execution order, {key, title, project_id, position}.
