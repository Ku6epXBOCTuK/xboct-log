# Deploy on a Linux VPS

The release contains a statically linked `xboct-log` binary, the `web` SPA
folder, the `install.sh` script and the templates in `deploy`. The server does
not need Node.js. The VPS needs Linux x86_64 with systemd, root access, `tar`,
`curl`, `sha256sum` and the standard util-linux commands.

The application lives in immutable versioned folders under
`/opt/xboct-log/releases`. The `/opt/xboct-log/current` symlink points to the
active version. All mutable files, including SQLite databases, media, backups
and logs, stay in `/var/lib/xboct-log`, outside the application folder. The
systemd unit makes the application folder read-only for the service.

## Install

Run the script from the unpacked archive:

```sh
tar -xzf xboct-log-0.26.0-linux-x64.tar.gz
cd xboct-log-0.26.0-linux-x64
sudo ./install.sh install --version 0.26.0 --domain tracker.example --admin alice
```

You can also download `install-linux.sh` from the release and let it fetch and
verify the matching archive:

```sh
curl -fsSLO https://github.com/Ku6epXBOCTuK/xboct-log/releases/latest/download/install-linux.sh
sudo bash install-linux.sh install --version 0.26.0 --domain tracker.example --admin alice
```

`--version` is optional when the script runs from the unpacked archive. The
script checks the archive version against `web/xboct-log-web.json` and checks
`SHA256SUMS` when it downloads a release. It creates the `xboct-log` system
user, the folders, `/etc/xboct-log/xboct-log.env`, the systemd unit and the
administrator account. It asks for the administrator password in the terminal
before the service starts. The service uses
`/opt/xboct-log/current/xboct-log --host 127.0.0.1 --no-open`.

The default loopback port is `45881`. Pass `--port` on install to change it. The
data folder is fixed to `/var/lib/xboct-log`; the systemd unit allows writes
only there.

Logs go to journald and to `/var/lib/xboct-log/logs/xboct-log.log`:

```sh
journalctl -u xboct-log -f
tail -f /var/lib/xboct-log/logs/xboct-log.log
```

The unit is in `/etc/systemd/system/xboct-log.service`. The installer owns this
file and replaces it on upgrade. Use `systemctl edit xboct-log` for local
overrides. The environment file is created once and is not overwritten on
upgrade.

## HTTPS reverse proxy

The installer configures Caddy or nginx when it finds one. It installs neither
proxy. Pass `--proxy caddy`, `--proxy nginx` or `--proxy none` when the choice
is not automatic. If both proxies are installed, the installer stops and asks
for an explicit choice.

Caddy uses its automatic HTTPS and the template in `deploy/Caddyfile.example`.
The installer writes `/etc/caddy/conf.d/xboct-log.caddy` and keeps one managed
`import` line in `/etc/caddy/Caddyfile`. Caddy validates the configuration
before the reload.

nginx uses the template in `deploy/nginx.conf.example`. The installer writes
`/etc/nginx/conf.d/xboct-log.conf`, runs `nginx -t`, checks that `nginx -T`
includes the file, and reloads nginx. nginx does not issue certificates. The
installer uses `/etc/letsencrypt/live/<domain>/fullchain.pem` and `privkey.pem`
by default. Pass `--tls-cert` and `--tls-key` for other paths. If the files are
missing, the installer stops before it changes the nginx configuration.

Both templates send the original `Host`, `X-Forwarded-Proto` and
`X-Forwarded-For`, disable response buffering for SSE and MCP streams, and allow
a body of 30 MB for one 20 MB attachment encoded as base64. Point DNS for the
domain at the VPS and open ports 80 and 443 before you run the installer.

## MCP with a token header

Create a named machine token for a user:

```sh
sudo runuser -u xboct-log -- /opt/xboct-log/current/xboct-log user token create alice --name "remote client" --data /var/lib/xboct-log
```

The token is printed once. Store it in the client environment as
`XBOCT_LOG_TOKEN`. A static header client does not use OAuth; set `oauth` to
`false`:

```json
{
	"mcp": {
		"xboct-log": {
			"type": "remote",
			"url": "https://tracker.example/mcp",
			"headers": {
				"x-xboct-token": "{env:XBOCT_LOG_TOKEN}"
			},
			"oauth": false
		}
	}
}
```

The server accepts the token in `Authorization: Bearer <token>` or
`x-xboct-token`. The token keeps the current permissions of its user and can be
revoked with `user token revoke`.

## Upgrade and rollback

Run the same script in `upgrade` mode:

```sh
sudo ./install.sh upgrade --version 0.27.0
```

The script downloads and verifies the new archive before it stops the old
service. It snapshots the whole data folder to
`/var/backups/xboct-log/data-<old-version>-<timestamp>.tar.gz`, installs the new
release folder, switches `/opt/xboct-log/current`, starts the service and waits
until `/api/health` reports the new version. If the health check fails, it stops
the new service, restores the old symlink, the old unit and the data snapshot,
and starts the old version again. The script keeps old release folders and data
snapshots for manual rollback.

For a manual rollback to a previous release:

```sh
sudo systemctl stop xboct-log
sudo ln -sfn /opt/xboct-log/releases/<old-version> /opt/xboct-log/current
sudo mv /var/lib/xboct-log /var/lib/xboct-log.failed
sudo tar -C /var/lib -xzf /var/backups/xboct-log/data-<old-version>-<timestamp>.tar.gz
sudo chown -R xboct-log:xboct-log /var/lib/xboct-log
sudo systemctl start xboct-log
```

Check health and the running version after every start:

```sh
curl -fsS http://127.0.0.1:45881/api/health
```

Keep the failed data folder until the rollback is confirmed. Remove it only
after the old instance is healthy.
