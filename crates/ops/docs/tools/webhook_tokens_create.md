Create a hook token for one project. The project must have a repository; set it
with projects_update first. name is a label, unique among active tokens of the
project; a revoked token frees its name. The response includes the secret token
value once; it is stored only as a hash and cannot be read again. Use the token
only in the Authorization: Bearer header of POST /api/hook. Keep it out of
source control, logs and URLs. Returns: the token record {id, project_id, name,
created_at, revoked_at} plus token.
