# xboct-log

A local-first task backlog: projects and tasks in one SQLite file.

## Install

- **Windows installer**: `xboct-log-<version>-win-x64-setup.exe` from
  [releases](https://github.com/Ku6epXBOCTuK/xboct-log/releases). It installs
  for the current user without admin rights. The shortcut uses port `45881` and
  the `%LOCALAPPDATA%\Xboct Log` folder.
- **Windows portable zip**: unpack it and run `xboct-log-portable.cmd`. Data
  stays in `data` next to the launcher.

An instance is a port plus a data folder. Both are required, and there are no
defaults. A server stops when another instance with a different `instanceId`
answers on its port. Run the binary with `--help` for the flags.

## Development

From source, use Node.js 26 or newer with pnpm and the Rust toolchain:

```sh
pnpm install
pnpm dev
```

The UI is served at `http://127.0.0.1:5173`. The server, including `/api`,
`/media` and `/mcp`, listens on `127.0.0.1:45883`. The dev run uses a data
folder inside this repository and has backups off. Never point it at another
instance. See [AGENTS.md](./AGENTS.md) for the full policy. Run `pnpm dev:seed`
to reset the dev database to generated sample data. The repository does not
download production data.

To match a measured data shape without copying values, capture the anonymous
`data_shape` result into a profile, then pass that profile and a fixed random
seed:

```sh
pnpm seed:profile --url http://127.0.0.1:45883 --out scripts/seed/profile.json
pnpm seed:profile --shape shape.json --out scripts/seed/profile.json
pnpm dev:seed --profile scripts/seed/profile.json --seed 42
```

`--url` calls `data_shape` over MCP; supply the address of the instance
yourself. `--shape` reads a result saved by any MCP client. The profile holds
only counts, length ranges and code-defined enum values. It must not contain
task titles, descriptions, names, tags or ids. `pnpm dev:seed` without
`--profile` uses `scripts/seed/profile.example.json`.

The request log is internal diagnostics: it keeps argument values and error text
so a call can be reconstructed. Use `data_shape`, not the log, when an
anonymized shape is needed.

## Restore

Restoring replaces the live database, so stop the server first. The command is
in the binary because it must work when the app is broken.

```sh
xboct-log restore list --data <dir>
xboct-log restore apply <path-to-snapshot> --data <dir>
```

The restore checks the snapshot and saves the current database before it
replaces the file. Automatic snapshots exist so a bad agent session can be
rolled back.

## MCP

Every operation is an MCP tool at `http://127.0.0.1:<port>/mcp`. There is no
authentication. Assume a network boundary in front of the deployment.

## Hooks

A git hook or CI job closes tasks with one POST to the loopback address. The
server finds the project by its repository, so the hook does not need an
operation name, a project id or the task prefix. Set `repo` on the project with
`projects_update` first. A repository may be omitted, but it must be unique; the
migration refuses to start when two projects share one.

```sh
curl -fsS -X POST http://127.0.0.1:45883/api/hook \
  -H 'content-type: application/json' \
  -H 'x-xboct-client: post-commit' \
  -d '{"remote":"https://github.com/acme/demo.git","tasks":[152,"LOG-153"],"reason":"fixed"}'
```

`tasks` accepts bare numbers and full task ids. A bare number belongs to the
project selected by `remote`; a full id from another project is rejected before
any task is closed. `reason` is `fixed`, `wontfix`, `obsolete`, `duplicate` or
`not-reproduced`. The response reports one item per task with `ok` or an
`error`. A task that does not exist fails only its own item.

The `x-xboct-client` header records the caller in activity. Use a short ASCII
name such as `post-commit`; no token or secret belongs in the URL or payload.
There is no authentication yet, so the endpoint is available only when the
server binds a loopback address. On `0.0.0.0` and other non-loopback addresses
it returns 404.

A post-commit hook can read the remote from git and pass a task number:

```sh
#!/bin/sh
REMOTE=$(git remote get-url origin)
curl -fsS -X POST http://127.0.0.1:45883/api/hook \
  -H 'content-type: application/json' \
  -H 'x-xboct-client: post-commit' \
  --data "{\"remote\":\"$REMOTE\",\"tasks\":[152],\"reason\":\"fixed\"}"
```

## More

- [Architecture](./docs/architecture.md): design decisions.
- [Working documents](./docs/working-documents.md): the tracker boundary.
- [VS Code extension](./vscode-extension/README.md): the editor client.
- [Agent policy](./AGENTS.md): development and production data rules.

## License

[MIT](./LICENSE)
