Archive or restore a tag by name: pass archived in patch next to name (e.g.
{name: 'design', patch: {archived: true}}). An archived tag keeps the tasks that
already carry it, but it disappears from tags_dictionary and tags_list. Using
the name again restores it. Returns: the tag - {name, archived, created_at}.
