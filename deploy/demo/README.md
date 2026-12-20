# Demo deployment

The demo is a separate xboct-log instance with generated content, the
`demo`/`demo` account and a scheduled reset to the pristine state. It uses its
own service, user, port, data folder and reverse proxy entries, so it can share
a host with another instance.

## Build the demo data

Run on a development machine with Node.js, pnpm and the Rust toolchain:

```sh
pnpm demo:build
```

The command builds the binary and SPA, fills a temporary data folder through
MCP, creates the `demo` member with `write` access to every demo project and
writes:

- `dist/xboct-log-demo-data-<version>.tar.gz` - pristine `xboct-log.db`,
  `auth.db` and `media` folder;
- `dist/xboct-log-demo-data-<version>.tar.gz.sha256` - checksum.

The generated content contains four active projects and one archived project,
tasks in every status, epics, blockers, comments, attachments, documents of
different kinds and global plans. The Node.js runtime is not needed on the VPS.

## Install on a VPS

Build or download the Linux release archive and upload it together with the demo
data archive and the `deploy/demo` folder. Then run as root:

```sh
sudo ./install.sh install \
  --domain demo.example \
  --archive /tmp/xboct-log-<version>-linux-x64.tar.gz \
  --demo-data /tmp/xboct-log-demo-data-<version>.tar.gz
```

Pass `--version <version>` instead of `--archive` to download the release
archive from GitHub. The installer:

- creates the `xboct-log-demo` system user and the folders under
  `/opt/xboct-log-demo`, `/var/lib/xboct-log-demo` and `/etc/xboct-log-demo`;
- installs the release into `/opt/xboct-log-demo/releases/<version>` and
  switches the `current` symlink;
- extracts the pristine data into `/var/lib/xboct-log-demo/pristine` owned by
  root and read-only for other users;
- writes the environment file with port `45882`, `XBOCT_LOG_BACKUP_DISABLED=1`
  and `XBOCT_LOG_PASSWORD_MIN_LENGTH=4`, so the `demo`/`demo` password and other
  short demo passwords are accepted;
- installs the systemd unit `xboct-log-demo.service`;
- installs `/usr/local/bin/xboct-log-demo-reset` and the cron file
  `/etc/cron.d/xboct-log-demo-reset`;
- configures Caddy or nginx when one of them is installed, like the regular
  installer. Pass `--proxy auto|caddy|nginx|none`, `--port` or
  `--tls-cert`/`--tls-key` when needed.

The service listens on `127.0.0.1:45882`. Point the demo DNS name at the VPS and
open ports 80 and 443 first.

## Reset schedule

Cron runs `/usr/local/bin/xboct-log-demo-reset` every 30 minutes. The script:

1. stops `xboct-log-demo`;
2. copies the pristine data into a fresh data folder and keeps the old logs;
3. starts the service and waits for `/api/health`;
4. deletes the previous data folder after a healthy start, or restores it when
   the new data fails the health check.

The reset also restores `auth.db`. Every reset signs out all users, so sign in
again with `demo`/`demo`. The script output goes to
`/var/log/xboct-log-demo-reset.log`.

Run a reset manually:

```sh
sudo /usr/local/bin/xboct-log-demo-reset
```

Check the timer entry and health:

```sh
cat /etc/cron.d/xboct-log-demo-reset
curl -fsS http://127.0.0.1:45882/api/health
```

## Upgrade

Upload the new release archive and the matching demo data archive, then run:

```sh
sudo ./install.sh upgrade \
  --archive /tmp/xboct-log-<version>-linux-x64.tar.gz \
  --demo-data /tmp/xboct-log-demo-data-<version>.tar.gz
```

The installer snapshots the current data into `/var/backups/xboct-log-demo`,
installs the new release and, when `--demo-data` is given, replaces the pristine
data. If the new version fails its health check, the installer restores the old
release, unit and data snapshot. Run the reset script after the upgrade to
switch the live demo data to the new pristine archive.

## Files

- `install.sh` - install and upgrade script.
- `xboct-log-demo.service` - systemd unit template.
- `xboct-log-demo.env.example` - environment file example.
- `reset.sh` - reset script copied to `/usr/local/bin/xboct-log-demo-reset`.
- `xboct-log-demo-reset.cron` - cron entry, every 30 minutes.
- `Caddyfile.example`, `nginx.conf.example` - reverse proxy templates.
