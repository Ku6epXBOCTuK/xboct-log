Create a project. name and prefix are required. The server generates a short id;
pass the returned id in every project_id parameter. The id cannot be changed
later. slug is generated from name, changes when the name is renamed and is not
an address. The prefix is 1-6 uppercase letters or digits, it is stored
uppercase and starts every task key of the project: 'LOG-42'. Prefixes with an
-ARCHn segment are reserved for archived projects, and PL is reserved for plans.
repo is optional and accepts a git URL; it is stored as canonical lowercase
host/owner/name. Returns: the created project - {id, slug, name, prefix, repo,
created_at, archived_at}.
