List tasks as a compact picker source: used to fill the epic, blocker and
related-task lists of the forms. Without q it returns every task of one project,
ordered by number. With q it searches the whole backlog, so a task of another
project can be found by its id or title. Search uses the same ranked trigram
index as tasks_list: it matches word forms and typos in titles, descriptions and
comments; exact numbers and ids are checked too. Returns: {items, total}. The
description is left out of the items. {{rule:plan-names}}
