# Architecture

The server is written in Rust. The SPA receives types and API paths from
generated Rust output. Tool counts, test scenarios and work status live in
`tools/list`, e2e and XBOCT-log, not in this file.

## Decisions

- `OpName` declares each operation once. REST routes and MCP tools come from the
  same registry.
- Write transactions go through the `Tx` guard with `BEGIN IMMEDIATE`. Without
  it, parallel writes return `SQLITE_BUSY_SNAPSHOT`.
- `unsafe` is allowed only in `core::db::ulower`. Other crates use
  `#![forbid(unsafe_code)]`.
- The SPA has no hand-written DTOs or API paths. OpenAPI publishes schema data
  and constants from Rust. Generation runs before `dev`, `check` and `build`;
  generated files stay out of the repository.
- The MCP catalog has two description levels. The `LAZY` flag marks tools whose
  full arguments load on demand. Instructions that reach the client context
  always contain the direct call form and the `search` fallback.

See [working-documents.md](./working-documents.md) for the tracker boundary.
