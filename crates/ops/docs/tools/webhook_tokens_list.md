List hook tokens of a project, including revoked ones. The token value and hash
are never returned. Returns: {items} - every item is {id, project_id, name,
created_at, revoked_at}; revoked_at is null for an active token.
