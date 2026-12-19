List projects; set includeArchived to also return archived ones. q filters by a
case-insensitive substring of the project id, slug, name, prefix or repo. repo
matches the repository exactly after canonicalization to lowercase
host/owner/name. Every item carries task_counts and epic_counts: the number of
its non-epic tasks and epics per status. Returns: {items} - every item is {id,
slug, name, prefix, repo, created_at, archived_at, task_counts, epic_counts}. id
is the immutable generated address used as project_id; slug is generated from
the name, changes on rename and is not an address; prefix is the namespace of
task keys such as LOG-42.
