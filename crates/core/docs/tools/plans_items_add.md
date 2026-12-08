Add a task or an epic to a plan by its full task id (e.g. 'LOG-42'); the task
may belong to any project and an epic can be an item too, without pulling in its
children. The plan stores the task's internal id, so a later tasks_move leaves
the item, its position and its notes untouched and only the displayed key
changes. Adding the same task twice is a conflict. Returns: the added item -
{key, title, project_id, is_epic, position, deleted}.
