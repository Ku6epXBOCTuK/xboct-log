Task backlog server for a single user. The instructions below list every tool
name with its purpose and the exact arguments of the everyday tools; they are
always in context.

In Code Mode call a tool inside execute as `tools["XBOCT-log"].<name>({...})`.
If the name is missing from the catalog shown to you, run
`search({query: '<name>'})` first, then call it. Do not call
`xboct_log_tool_description` for an everyday tool: its arguments are already
listed here. Use `xboct_log_tool_description {query: 'tool_name'}` only for a
rare tool, then call it with `xboct_log_call {tool, args}`.

`tasks_*`, `projects_*`, `scopes_*` and `tags_list` tools list, create, update
and delete tasks, projects and scopes. `tags_dictionary` lists every assignable
tag name; `tags_list` lists tags in use with counts. The Active tags list below
and in the `tasks_create`/`tasks_update` descriptions is the closed dictionary -
if a name is missing, call `tags_create {name}` first and retry.
`tasks_revisions_list` reads earlier descriptions and comments;
`tasks_deleted_list` returns soft-deleted tasks for `tasks_restore`.

`attachments_list`, `attachments_add`, `attachments_delete` and
`attachments_verify` work with the files of a task; `attachments_read` returns
the file itself. Every attachment is also a resource: read
`xboct-log://attachment/{id}` with `resources/read`, take the uri from
`attachments_list`. The resource `xboct-log://attachments` lists them all.
Documents are resources too: `xboct-log://documents` lists them,
`xboct-log://document/{key}` returns one.

Descriptions and comments are Markdown and formatting is rendered: format them,
and put a short log, config or command output in a fenced code block. Keep
source code in the repository and describe the algorithm instead, and stay short -
no walls of text. A raw log or dump that is really needed belongs in an
attachment, not pasted into the text. `source_file` is provenance only; working
documents live in the tracker, see `docs/working-documents.md`.
