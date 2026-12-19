# Architecture

The server is written in Rust. The SPA receives types and API paths from
generated Rust output. Tool counts, test scenarios and work status live in
`tools/list`, e2e and XBOCT-log, not in this file.

## Decisions

- `ops` owns the operation catalog. Names, summaries and flags live on `Op`, the
  `OPERATIONS` table lists implementations once, and metadata, schemas and
  dispatch are derived from it. `core` knows no operation names; the
  `activity_list` filter is validated against the catalog in `ops`.
- `core::shape` is the only place that names tables, columns and code-defined
  values for anonymous data shape. `data_shape` publishes its facts; the seed
  profile is derived from those facts and stays a file input to the generator.
- Write transactions go through the `Tx` guard with `BEGIN IMMEDIATE`. Without
  it, parallel writes return `SQLITE_BUSY_SNAPSHOT`. The `ops` pipeline opens
  one transaction per command and passes it to `core` through `Sql`; state,
  activity and idempotency receipts commit together. Queries use a pooled
  connection. Backups, the request log and change events stay outside the
  transaction. The MCP layer runs auto-backup before a command, so the snapshot
  shows the state before the change. A backup failure rejects the command before
  any change.
- `unsafe` is allowed only in `core::db::ulower`. Other crates use
  `#![forbid(unsafe_code)]`.
- The SPA has no hand-written DTOs or API paths. OpenAPI publishes schema data
  and constants from Rust. Generation runs before `dev`, `check` and `build`;
  generated files stay out of the repository.
- Tool documentation has one source per surface. Operation bodies are Markdown
  files in `crates/ops/docs/tools`; server-only tools keep theirs in
  `crates/server/docs/tools`. Shared argument rules live once in
  `crates/core/docs/rules/*.md`: build scripts resolve `{{rule:id}}` markers and
  write finished strings into `OUT_DIR`, and schemars field descriptions use the
  same generated constants. Every tool with a `TaskList` output and every plan
  tool that counts or lists members must use the pagination and plan-membership
  rules; `pnpm check:tool-docs` derives the tool set from
  `crates/ops/docs/tools`. The `LAZY` flag marks tools whose full arguments load
  on demand. Tools in `tools/list` carry the summary;
  `xboct_log_tool_description` returns the full body. Instructions that reach
  the client context always contain the direct call form and the `search`
  fallback. To find the source of text from a rendered description, search the
  phrase in `crates/core/docs`, `crates/ops/docs` and `crates/server/docs`;
  `pnpm check:tool-docs` lists every rule with its usage sites.
- One explicit data folder owns all mutable state. `core::DataDir` derives the
  database, auth, sessions, media, backups, logs and instance files from that
  root; `Config` carries it and ignores path variables outside it. The SPA is
  not embedded: the server loads `<exe_dir>/web`, checks `xboct-log-web.json`
  for its app name and version at startup, and serves it with SPA fallback.
- A release artifact is an immutable application directory: the binary, `web`
  and deploy templates for one version. The Linux installer keeps versioned
  directories under `/opt/xboct-log/releases`, switches one `current` symlink
  and keeps mutable data outside under `/var/lib/xboct-log`; upgrades snapshot
  that data and roll back the link and snapshot when health fails. CI is the
  only release publisher. The server writes each log event to the log file and
  stderr, so systemd journald and the file receive the same stream. A public
  origin or non-loopback bind requires a configured administrator account.
- OAuth state in `auth.db` belongs to the server's auth module. One public
  origin is built at startup from `XBOCT_LOG_PUBLIC_URL` or the loopback bind
  address; it drives OAuth metadata, token audiences and the MCP host check.
  OAuth access tokens work only on `/mcp`; REST routes accept sessions and
  machine tokens. `/api/hook` accepts only a project hook token as
  `Authorization: Bearer`; a hook token grants only `hook` for its project and
  is stored as a SHA-256 hash in the task database.
- One request policy resolves the scheme and client address once from the peer
  and forwarded headers. Only a loopback peer in https-origin mode is a trusted
  proxy; direct requests ignore those headers. The HTTP body limit and the MCP
  request limit derive from the attachment size limit in `core`.

See [working-documents.md](./working-documents.md) for the tracker boundary.
