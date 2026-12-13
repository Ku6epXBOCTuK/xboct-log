Task backlog server for a single user. The instructions below list every tool
name with its purpose and the exact arguments of the everyday tools; they are
always in context.

In Code Mode call a tool inside execute as `tools["XBOCT-log"].<name>({...})`.
If the name is missing from the catalog shown to you, run
`search({query: '<name>'})` first, then call it. Do not call
`xboct_log_tool_description` for an everyday tool: its arguments are already
listed here. Use `xboct_log_tool_description {query: 'tool_name'}` only for a
rare tool, then call it with `xboct_log_call {tool, args}`.

For writes that must succeed or fail together, use
`xboct_log_batch {calls: [{tool, args}]}` once. Steps share one server-side
transaction; refer to an earlier result with `{"$ref": "0.id"}` in a later
step's args, using the step index and a field path. References only point
backwards. The first failing step rolls back all steps and reports its index,
tool, kind and message. Read first with a normal tool when you need to branch on
the result before writing.

`tasks_*`, `projects_*`, `scopes_*` and `tags_list` tools list, create, update
and delete tasks, projects and scopes. `tags_dictionary` lists every assignable
tag name; `tags_list` lists tags in use with counts. Read `tags_dictionary`
before inventing a name and reuse the exact existing name: near duplicates pile
up in the dictionary. A name that is not in it is created with the task.
`tags_create` adds a name without creating a task. `tasks_revisions_list` reads
earlier descriptions and comments; `tasks_deleted_list` returns soft-deleted
tasks for `tasks_restore`. `tasks_create` accepts attachments and links in the
same call. Pass them there when a task and its extras belong together: a bad
file or an unknown target creates no task and writes no file.

`attachments_list`, `attachments_add`, `attachments_delete` and
`attachments_verify` work with the files of a task; `attachments_read` returns
the file itself. Every attachment is also a resource: read
`xboct-log://attachment/{id}` with `resources/read`, take the uri from
`attachments_list`. The resource `xboct-log://attachments` lists them all.
Documents are resources too: `xboct-log://documents` lists them,
`xboct-log://document/{key}` returns one.

Descriptions and comments: {{rule:markdown-body}} Stay short - no walls of text.
Code reference on a task: {{rule:code-ref}} Free text: {{rule:stable-reference}}
