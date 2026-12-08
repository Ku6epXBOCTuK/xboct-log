List tasks as a compact picker source: used to fill the epic, blocker and
related-task lists of the forms. Without q it returns every task of one project,
ordered by number. With q it searches the whole backlog, so a task of another
project can be found by its id or title. Returns: {items, total}. The
description is left out of the items; every item keeps plan_ids and adds
plan_names ({id, name}) for readable plan references.
