# Architecture

The server is written in Rust. The SPA receives types and API paths from
generated Rust output. Tool counts, test scenarios and work status live in
`tools/list`, e2e and XBOCT-log, not in this file.

## Decisions

- `OpName` declares each operation once. REST routes and MCP tools come from the
  same registry.
- `core::shape` is the only place that names tables, columns and code-defined
  values for anonymous data shape. `data_shape` publishes its facts; the seed
  profile is derived from those facts and stays a file input to the generator.
- Write transactions go through the `Tx` guard with `BEGIN IMMEDIATE`. Without
  it, parallel writes return `SQLITE_BUSY_SNAPSHOT`.
- `unsafe` is allowed only in `core::db::ulower`. Other crates use
  `#![forbid(unsafe_code)]`.
- The SPA has no hand-written DTOs or API paths. OpenAPI publishes schema data
  and constants from Rust. Generation runs before `dev`, `check` and `build`;
  generated files stay out of the repository.
- Tool documentation has one source. `op_names!` holds each operation name, its
  one-sentence summary and its Markdown body; `OpName::doc()` feeds MCP tools,
  the catalog, instructions and OpenAPI. The build scripts join the bodies with
  the single-copy rules in `docs/rules/*.md` at `{{rule:id}}` markers and write
  the finished strings into `OUT_DIR`, so no surface sees a placeholder. Shared
  argument rules come from the same files through `include_str!` in schemars
  attributes. Every tool with a `TaskList` output and every plan tool that
  counts or lists members must use the pagination and plan-membership rules;
  `pnpm check:tool-docs` derives the tool set from the ops source. The `LAZY`
  flag marks tools whose full arguments load on demand. Tools in `tools/list`
  carry the summary; `xboct_log_tool_description` returns the full body.
  Instructions that reach the client context always contain the direct call form
  and the `search` fallback. To find the source of text from a rendered
  description, search the phrase in `crates/core/docs` and
  `crates/*/src/lib.rs`; `pnpm check:tool-docs` lists every rule with its usage
  sites.

See [working-documents.md](./working-documents.md) for the tracker boundary.
