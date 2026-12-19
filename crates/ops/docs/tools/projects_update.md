Rename a project, change its archived flag or set its repository. Pass the
fields to change in patch next to project_id (e.g. {project_id: '7K8B9A', patch:
{name: 'Shop'}}). The id is immutable; renaming name updates slug only. Task
keys are computed as 'PREFIX-NUMBER' from the current prefix and the per-project
number, so no task row is rewritten. Archiving moves prefix to 'PREFIX-ARCHn'
and slug to 'slug-archn', so a new project can reuse the old prefix and slug.
Restoring takes the original handles back when they are still free. Internal
links stay on stable internal task rows, so old 'PREFIX-N' strings in external
notes stop resolving. -ARCHn segments cannot be assigned by hand. repo takes
host/owner/name or a git URL, is normalized to canonical lowercase, and null
clears it. Returns: the updated project - {id, slug, name, prefix, repo,
created_at, archived_at}.
