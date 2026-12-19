Revoke a hook token by token_id. The token stops authenticating hook calls at
once and stays in the project history with revoked_at set. Revoking an already
revoked token returns the record unchanged. Returns: the token record {id,
project_id, name, created_at, revoked_at}.
