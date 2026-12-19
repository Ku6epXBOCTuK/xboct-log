# xboct-log

A local-first task backlog: projects and tasks in one SQLite file.

## Install

- **Windows installer**: `xboct-log-<version>-win-x64-setup.exe` from
  [releases](https://github.com/Ku6epXBOCTuK/xboct-log/releases). It installs
  for the current user without admin rights. The shortcut uses port `45881` and
  the `%LOCALAPPDATA%\Xboct Log` folder.
- **Windows portable zip**: unpack it and run `xboct-log-portable.cmd`. Data
  stays in `data` next to the launcher.
- **Linux VPS**: unpack `xboct-log-<version>-linux-x64.tar.gz` and run
  `sudo ./install.sh install --version <version> --domain <host> --admin <name>`.
  The script installs the static binary, systemd unit, data folder outside the
  application and optional Caddy or nginx configuration. It needs no Node.js.
  See [deploy/README.md](./deploy/README.md) for install, HTTPS, MCP and
  upgrade.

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

## Authentication

A data folder with no users runs in local mode: the UI opens without a sign-in,
and the local server has full access. Start a non-loopback instance only after
creating at least one administrator. An instance administrator is created
explicitly with `--admin`; other new users are members without any project
access:

```sh
xboct-log user add alice --admin --data <dir>
xboct-log user add bob --data <dir>
xboct-log user grant bob <project_id> read --data <dir>
xboct-log user grant bob <project_id> write --data <dir>
xboct-log user revoke bob <project_id> --data <dir>
xboct-log user promote bob --data <dir>
xboct-log user demote bob --data <dir>
xboct-log user list --data <dir>
xboct-log user reset bob --data <dir>
xboct-log user token create bob --name "CI agent" --data <dir>
xboct-log user token list bob --data <dir>
xboct-log user token revoke <token_id> --data <dir>
xboct-log user app list bob --data <dir>
xboct-log user app revoke bob <client_id> --data <dir>
```

The commands read the password from the terminal or stdin. A password never goes
into argv, logs or the request log. `reset` also revokes all sessions, machine
tokens and connected OAuth applications of that user. Adding, resetting and
changing grants take effect without restarting the server; the running server
reads the current accounts and permissions on the next request. Existing
accounts from an older `auth.db` become administrators on the first start.

`user token create` prints the machine token once. The server stores only its
hash in `<data>/auth.db`; the name labels it in `user token list`, and
`user token revoke` removes it by id.

An administrator signed in to a remote instance manages the same accounts from
the `Users` page: list accounts, create a user with a role, reset a password,
revoke sessions, and revoke machine tokens and connected OAuth applications.
Members do not see `Users`, `Backups` or `Activity`, and a direct visit
redirects to `/tasks`; the server still checks the role on every request. Local
mode has no `Users` page because account authentication is disabled.

A member gets access only to projects with an explicit grant. A `read` grant
allows queries, list counts, comments and attachment reads in that project. A
`write` grant allows all operations in the project, including creating and
editing tasks, documents, scopes, comments and attachments. The inbox is an
ordinary project and needs its own grant. Operations that touch two projects,
such as moving a task or creating a cross-project link, need write access to
both.

Instance administrators can create and change projects, manage plans and their
metadata, notes and document links, manage backups and restores, read the
activity and request logs, read the data shape, manage assignees and archive or
rename tags. Any member with write access to at least one project can create or
restore a tag; a member can add or remove tasks of projects with write access in
a plan the member can read. An empty plan is visible only to administrators.
Project grants require an existing project id; archived projects stay valid for
grants. Permissions are stored in `<data>/auth.db`. The server reads grant
changes made by the `user` commands and changes made inside the server process
on the next HTTP or MCP call. Sessions stay valid until they expire or a
password reset, and machine tokens until they are revoked or a password reset. A
project the caller cannot read is reported as `404 Not Found`; a readable
project where the caller lacks write access is `403 Forbidden`. An operation
that fails the permission check is not cached by idempotency.

The live change stream at `/api/events` sends full invalidation metadata
(sequence, entity, operation, source and client) to administrators and local
mode, and only the sequence and entity to other members. It sends no project or
task rows.

With at least one user, every route except `/api/health`, `/api/auth/*`, the
OAuth discovery and authorization endpoints, and `/api/hook` requires a session
or a machine token. The browser signs in at `/login` and gets an HttpOnly
cookie. REST API and `/mcp` clients send a session token from
`POST /api/auth/login` or a named machine token from `user token create` as
`Authorization: Bearer <token>` or `x-xboct-token`. A machine token is never
accepted from a cookie. Its permissions follow the current grants of its user,
and a password reset revokes all machine tokens of that user. Session tokens in
headers keep working until they expire. `/api/hook` accepts only a project hook
token sent as `Authorization: Bearer <token>`; sessions, machine tokens, cookies
and `x-xboct-token` are rejected there, and a hook token is rejected on every
other route. `XBOCT_LOG_SESSION_TTL_SECS` sets the session lifetime; the default
is 604800. Accounts, sessions, machine tokens and OAuth state live in
`<data>/auth.db`, separate from backups of the task database.

Set `XBOCT_LOG_PUBLIC_URL` to the browser-facing origin, for example
`https://tracker.example`, when the server runs behind a reverse proxy or binds
a non-loopback host. The value must contain only scheme, host and optional port.
Loopback servers derive the origin from `--host` and the bound port when the
variable is unset. A non-loopback server refuses to start without the variable.
The origin is fixed for the lifetime of the process and is used in OAuth
metadata, tokens, redirects and the MCP `Host` check.

Behind the loopback reverse proxy, use the template in
`deploy/Caddyfile.example`. The proxy must preserve the public `Host` header and
send `X-Forwarded-Proto` and `X-Forwarded-For`. The server trusts these headers
only from a loopback peer when `XBOCT_LOG_PUBLIC_URL` uses `https`. Sign-in over
HTTPS through the proxy sets a `Secure` cookie; a direct loopback request gets a
cookie without `Secure`; a direct non-loopback sign-in over HTTP returns 403.
The server, MCP and the template accept request bodies with one 20 MB attachment
encoded as base64.

Sign-in attempts are limited per client address and per address plus username.
Ten failed attempts for one username or 100 from one address within 900 seconds
return HTTP 429 with `Retry-After`. The source is the peer address. In proxy
mode the rightmost `X-Forwarded-For` value from the loopback proxy is used; the
proxy must append or replace that header. `xboct-log user reset` clears the
attempts of that username. Change the limits with
`XBOCT_LOG_LOGIN_MAX_PER_USER`, `XBOCT_LOG_LOGIN_MAX_PER_SOURCE` and
`XBOCT_LOG_LOGIN_WINDOW_SECS`.

## MCP

Every operation is an MCP tool at `http://127.0.0.1:<port>/mcp` or
`<public-url>/mcp`. In local mode no token is needed.

With users configured, browser MCP clients connect through OAuth 2.1. Add the
MCP URL to the client; the server publishes protected resource metadata at
`/.well-known/oauth-protected-resource/mcp`, authorization server metadata at
`/.well-known/oauth-authorization-server`, dynamic client registration at
`POST /oauth/register` and client metadata documents at HTTPS `client_id` URLs.
The client opens `/oauth/authorize` with PKCE `S256`, the user signs in and
approves the request at `/oauth/consent`, and the client receives a short-lived
access token bound to `<public-url>/mcp` and the `mcp` scope plus a rotating
refresh token. Refresh token reuse revokes the whole authorization. OAuth access
tokens work only on `/mcp`, never on the REST API. Disconnect a client at
`/account` or with `xboct-log user app revoke <username> <client_id>`; a
password reset disconnects every OAuth client of that user. An authenticated
user changes their own password at `/account`: the server checks the current
password, keeps the current session, and revokes other sessions, machine tokens
and connected OAuth applications.

CLI and agent clients can keep using a named machine token with a static header:

```json
{
	"servers": {
		"xboct-log": {
			"type": "http",
			"url": "http://127.0.0.1:45883/mcp",
			"headers": { "x-xboct-token": "${env:XBOCT_LOG_TOKEN}" }
		}
	}
}
```

Create a machine token with
`xboct-log user token create <username> --name <label>` and keep the printed
value in the environment variable, not in a tracked file. The token is shown
once. A session token from `POST /api/auth/login` also works in the header until
it expires. Every MCP call records the token's user as the actor in activity and
in the request log. A remote client with a static token header must set
`"oauth": false`; see [deploy/README.md](./deploy/README.md) for the full client
example.

## Hooks

A git hook or CI job closes tasks with one POST to the loopback address using a
project hook token. The token selects exactly one project; `remote` only has to
match the repository of that project. Set `repo` on the project with
`projects_update` before creating a token. A repository may be omitted, but it
must be unique; the migration refuses to start when two projects share one.

Create a token with `webhook_tokens_create` through MCP or REST:

```sh
curl -fsS -X POST http://127.0.0.1:45883/api/webhook_tokens_create \
  -H 'content-type: application/json' \
  -d '{"project_id":"<project id>","name":"post-commit"}'
```

The response contains the token value once. The server stores only its SHA-256
hash; the value cannot be read again and does not appear in
`webhook_tokens_list`. Keep it in an untracked environment variable or secret
store, never in a tracked file, a URL or a payload.

```sh
curl -fsS -X POST http://127.0.0.1:45883/api/hook \
  -H 'content-type: application/json' \
  -H 'Authorization: Bearer <hook token>' \
  -H 'x-xboct-client: post-commit' \
  -d '{"remote":"https://github.com/acme/demo.git","tasks":[152,"LOG-153"],"reason":"fixed"}'
```

`remote` is normalized to host/owner/name and compared with the repository of
the project selected by the token; a different repository returns 403. `tasks`
accepts bare numbers and full task ids. A bare number belongs to the token
project; a full id from another project is rejected before any task is closed.
`reason` is `fixed`, `wontfix`, `obsolete`, `duplicate` or `not-reproduced`. The
response reports one item per task with `ok` or an `error`. A task that does not
exist fails only its own item.

The `x-xboct-client` header records the caller in activity. Use a short ASCII
name such as `post-commit`; no token or secret belongs in the URL or payload.
The endpoint is available only when the server binds a loopback address; on
`0.0.0.0` and other non-loopback addresses it returns 404. It always requires a
valid project hook token, even in local mode. A missing, invalid or revoked
token returns 401. A hook token works only on `/api/hook` and only for its
project.

Two active tokens may exist at once. To rotate, create a new token, switch the
client to it, then revoke the old one with `webhook_tokens_revoke`. A revoked
token stops working immediately and stays in `webhook_tokens_list` history with
`revoked_at` set.

A post-commit hook can read the remote from git and pass a task number:

```sh
#!/bin/sh
REMOTE=$(git remote get-url origin)
curl -fsS -X POST http://127.0.0.1:45883/api/hook \
  -H 'content-type: application/json' \
  -H 'x-xboct-client: post-commit' \
  -H "Authorization: Bearer $XBOCT_LOG_HOOK_TOKEN" \
  --data "{\"remote\":\"$REMOTE\",\"tasks\":[152],\"reason\":\"fixed\"}"
```

## More

- [Architecture](./docs/architecture.md): design decisions.
- [Working documents](./docs/working-documents.md): the tracker boundary.
- [VS Code extension](./vscode-extension/README.md): the editor client.
- [Agent policy](./AGENTS.md): development and production data rules.

## License

[MIT](./LICENSE)
