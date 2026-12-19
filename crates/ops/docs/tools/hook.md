Close tasks from a hook payload. The hook token selects one project; remote must
canonicalize to the repository of that project or the call is rejected. A task
may be a bare number or a full task id; bare numbers are scoped to the token
project and a full id from another project is rejected before any write.
{{rule:task-id}} Returns: {{rule:batch-result}}, where index is the position in
the request list and id is the resolved task id.
