# Working documents

Working documents live in the tracker. Moving existing markdown into the tracker
is a one-time step per project, not an ongoing import.

Move plans, planning notes, PRDs, architecture notes, ADRs, research, specs and
other working notes. `source_file` records provenance only; it is not an import
key.

Keep these files in the repository: `AGENTS.md`, every `README.md`, the
generated root `CHANGELOG.md`, fixtures, generated files and source code,
including code comments. Do not create tracker documents for them.

Use the existing tools one item at a time. There is no batch importer or upsert.
Tool arguments, key formats and soft-delete behavior are in `tools/list`.
