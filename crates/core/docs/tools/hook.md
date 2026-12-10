Close tasks from a hook payload. The remote selects one project by its
repository. A task may be a bare number or a full task id; bare numbers are
scoped to that project and a full id from another project is rejected before any
write. Every reference must use the {{rule:task-id}} Returns:
{{rule:batch-result}}, where index is the position in the request list and id is
the resolved task id.
