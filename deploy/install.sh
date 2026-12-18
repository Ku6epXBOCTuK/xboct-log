#!/usr/bin/env bash
set -euo pipefail

APP_ROOT=/opt/xboct-log
RELEASES_DIR=$APP_ROOT/releases
CURRENT_LINK=$APP_ROOT/current
ETC_DIR=/etc/xboct-log
ENV_FILE=$ETC_DIR/xboct-log.env
UNIT_FILE=/etc/systemd/system/xboct-log.service
SERVICE_NAME=xboct-log
SERVICE_USER=xboct-log
SERVICE_GROUP=xboct-log
DATA_DIR=/var/lib/xboct-log
BACKUP_DIR=/var/backups/xboct-log
REPO=Ku6epXBOCTuK/xboct-log
SCRIPT_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)

MODE=${1:-}
if [[ -z $MODE || $MODE == -h || $MODE == --help ]]; then
	cat <<'EOF'
Usage:
  install.sh install --version VERSION --domain HOST --admin USER [options]
  install.sh upgrade --version VERSION [options]

Options:
  --archive FILE    use a local release archive
  --port PORT       loopback port, default 45881
  --proxy MODE      auto, caddy, nginx or none, default auto
  --tls-cert FILE   nginx certificate chain
  --tls-key FILE    nginx private key
EOF
	exit 0
fi
[[ $MODE == install || $MODE == upgrade ]] || {
	echo "install.sh: unknown command: $MODE" >&2
	exit 1
}
shift

VERSION=""
DOMAIN=""
ADMIN=""
PORT=45881
ARCHIVE=""
PROXY=auto
TLS_CERT=""
TLS_KEY=""

while (($#)); do
	case "$1" in
	--version)
		(($# >= 2)) || { echo "install.sh: --version needs a value" >&2; exit 1; }
		VERSION=$2
		shift 2
		;;
	--domain)
		(($# >= 2)) || { echo "install.sh: --domain needs a value" >&2; exit 1; }
		DOMAIN=$2
		shift 2
		;;
	--admin)
		(($# >= 2)) || { echo "install.sh: --admin needs a value" >&2; exit 1; }
		ADMIN=$2
		shift 2
		;;
	--port)
		(($# >= 2)) || { echo "install.sh: --port needs a value" >&2; exit 1; }
		PORT=$2
		shift 2
		;;
	--archive)
		(($# >= 2)) || { echo "install.sh: --archive needs a value" >&2; exit 1; }
		ARCHIVE=$2
		shift 2
		;;
	--proxy)
		(($# >= 2)) || { echo "install.sh: --proxy needs a value" >&2; exit 1; }
		PROXY=$2
		shift 2
		;;
	--tls-cert)
		(($# >= 2)) || { echo "install.sh: --tls-cert needs a value" >&2; exit 1; }
		TLS_CERT=$2
		shift 2
		;;
	--tls-key)
		(($# >= 2)) || { echo "install.sh: --tls-key needs a value" >&2; exit 1; }
		TLS_KEY=$2
		shift 2
		;;
	-h | --help)
		exec "$0" --help
		;;
	*)
		echo "install.sh: unknown argument: $1" >&2
		exit 1
		;;
	esac
done

fail() {
	echo "install.sh: $*" >&2
	exit 1
}

[[ $(id -u) -eq 0 ]] || fail "run as root"
[[ $(uname -s) == Linux ]] || fail "Linux is required"
[[ $(uname -m) == x86_64 ]] || fail "x86_64 is required"
[[ $PORT =~ ^[0-9]+$ ]] && ((PORT >= 1 && PORT <= 65535)) || fail "invalid port: $PORT"
[[ $PROXY == auto || $PROXY == caddy || $PROXY == nginx || $PROXY == none ]] || fail "invalid --proxy: $PROXY"
if [[ -n $TLS_CERT || -n $TLS_KEY ]]; then
	[[ -n $TLS_CERT && -n $TLS_KEY ]] || fail "--tls-cert and --tls-key must be given together"
fi
if [[ -n $DOMAIN ]]; then
	[[ $DOMAIN =~ ^[A-Za-z0-9]([A-Za-z0-9.-]*[A-Za-z0-9])?$ ]] || fail "invalid domain: $DOMAIN"
fi
if [[ -n $ADMIN ]]; then
	[[ $ADMIN =~ ^[A-Za-z0-9._-]+$ ]] || fail "invalid administrator name: $ADMIN"
fi

for command in tar sha256sum systemctl curl install mktemp getent useradd groupadd runuser ln mv cp rm grep tr date readlink find chmod chown sleep sed; do
	command -v "$command" >/dev/null 2>&1 || fail "$command is required"
done

TMP=$(mktemp -d)
cleanup() {
	rm -rf "$TMP"
	if [[ -n ${UNIT_TMP:-} ]]; then rm -f "$UNIT_TMP"; fi
	if [[ -n ${LINK_TMP:-} ]]; then rm -f "$LINK_TMP"; fi
}
trap cleanup EXIT

TARGET=""
SNAPSHOT=""
OLD_RELEASE=""
OLD_VERSION=""
UNIT_BACKUP=""
SOURCE=""

env_value() {
	local name=$1
	local line
	line=$(grep -E "^${name}=" "$ENV_FILE" | tail -n 1 || true)
	printf '%s' "${line#*=}"
}

manifest_value() {
	local name=$1
	local text=$2
	printf '%s' "$text" | sed -n "s/.*\"${name}\"[[:space:]]*:[[:space:]]*\"\([^\"]*\)\".*/\1/p"
}

if [[ $MODE == install ]]; then
	[[ -n $DOMAIN ]] || fail "--domain is required with install"
	[[ -n $ADMIN ]] || fail "--admin is required with install"
	[[ ! -e $CURRENT_LINK ]] || fail "xboct-log is already installed; use upgrade"
	[[ ! -e $ENV_FILE ]] || fail "$ENV_FILE already exists; use upgrade or remove it"
	[[ -t 0 ]] || fail "install needs a terminal to set the administrator password"
else
	[[ -n $ADMIN ]] && fail "--admin is only valid with install"
	[[ -n $DOMAIN ]] && fail "--domain is only valid with install"
	[[ -L $CURRENT_LINK || -d $CURRENT_LINK ]] || fail "xboct-log is not installed; use install"
	[[ -f $ENV_FILE ]] || fail "$ENV_FILE is missing"
	OLD_RELEASE=$(readlink "$CURRENT_LINK" || true)
	[[ -n $OLD_RELEASE && -d $OLD_RELEASE ]] || fail "the current release link is broken"
	OLD_VERSION=$(basename "$OLD_RELEASE")
	PORT=$(env_value XBOCT_LOG_PORT)
	[[ $PORT =~ ^[0-9]+$ ]] && ((PORT >= 1 && PORT <= 65535)) || fail "invalid port in $ENV_FILE"
	ENV_DATA=$(env_value XBOCT_LOG_DATA)
	[[ $ENV_DATA == "$DATA_DIR" ]] || fail "$ENV_FILE must set XBOCT_LOG_DATA=$DATA_DIR"
	PUBLIC_URL=$(env_value XBOCT_LOG_PUBLIC_URL)
	if [[ $PUBLIC_URL == https://* ]]; then
		DOMAIN=${PUBLIC_URL#https://}
		DOMAIN=${DOMAIN%%/*}
		DOMAIN=${DOMAIN%%:*}
		[[ $DOMAIN =~ ^[A-Za-z0-9]([A-Za-z0-9.-]*[A-Za-z0-9])?$ ]] || fail "invalid XBOCT_LOG_PUBLIC_URL: $PUBLIC_URL"
	fi
fi

resolve_proxy() {
	if [[ $PROXY == auto ]]; then
		local has_caddy=0 has_nginx=0
		command -v caddy >/dev/null 2>&1 && has_caddy=1
		command -v nginx >/dev/null 2>&1 && has_nginx=1
		if ((has_caddy && has_nginx)); then
			fail "both caddy and nginx are installed; pass --proxy caddy or --proxy nginx"
		elif ((has_caddy)); then
			PROXY=caddy
		elif ((has_nginx)); then
			PROXY=nginx
		else
			PROXY=none
		fi
	fi
	if [[ $PROXY == caddy ]]; then
		command -v caddy >/dev/null 2>&1 || fail "caddy is not installed"
		[[ -z $TLS_CERT && -z $TLS_KEY ]] || fail "--tls-cert and --tls-key are valid only for nginx"
	fi
	if [[ $PROXY != none && -z $DOMAIN ]]; then
		fail "HTTPS proxy configuration needs a public https origin"
	fi
	if [[ $PROXY == nginx ]]; then
		command -v nginx >/dev/null 2>&1 || fail "nginx is not installed"
		if [[ -z $TLS_CERT ]]; then
			TLS_CERT=/etc/letsencrypt/live/$DOMAIN/fullchain.pem
			TLS_KEY=/etc/letsencrypt/live/$DOMAIN/privkey.pem
		fi
		[[ -r $TLS_CERT ]] || fail "TLS certificate is missing: $TLS_CERT (obtain it before installing)"
		[[ -r $TLS_KEY ]] || fail "TLS private key is missing: $TLS_KEY (obtain it before installing)"
	fi
	if [[ $PROXY == none && -n $TLS_CERT ]]; then
		fail "--tls-cert and --tls-key need --proxy nginx"
	fi
}

resolve_proxy

if [[ -n $ARCHIVE ]]; then
	[[ -f $ARCHIVE ]] || fail "archive does not exist: $ARCHIVE"
	ARCHIVE=$(cd -- "$(dirname -- "$ARCHIVE")" && pwd)/$(basename -- "$ARCHIVE")
	if [[ -f "$(dirname -- "$ARCHIVE")/SHA256SUMS" ]]; then
		(cd -- "$(dirname -- "$ARCHIVE")" && grep -E "  $(basename -- "$ARCHIVE")\$" SHA256SUMS | sha256sum -c -) || fail "checksum verification failed for $ARCHIVE"
	fi
	tar -xzf "$ARCHIVE" -C "$TMP"
	SOURCE=$(find "$TMP" -mindepth 1 -maxdepth 1 -type d -print -quit)
elif [[ -f "$SCRIPT_DIR/xboct-log" && -d "$SCRIPT_DIR/web" ]]; then
	SOURCE=$SCRIPT_DIR
else
	[[ -n $VERSION ]] || fail "--version is required when the script is not inside a release archive"
	[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "invalid version: $VERSION"
	ASSET=xboct-log-$VERSION-linux-x64.tar.gz
	BASE=https://github.com/$REPO/releases/download/v$VERSION
	curl -fsSL "$BASE/$ASSET" -o "$TMP/$ASSET" || fail "cannot download $ASSET"
	curl -fsSL "$BASE/SHA256SUMS" -o "$TMP/SHA256SUMS" || fail "cannot download SHA256SUMS"
	(cd -- "$TMP" && grep -E "  ${ASSET}\$" SHA256SUMS | sha256sum -c -) || fail "checksum verification failed for $ASSET"
	mkdir -p "$TMP/extract"
	tar -xzf "$TMP/$ASSET" -C "$TMP/extract"
	SOURCE=$(find "$TMP/extract" -mindepth 1 -maxdepth 1 -type d -print -quit)
fi

[[ -n $SOURCE && -d $SOURCE ]] || fail "release archive has no application directory"
for file in xboct-log web/index.html web/xboct-log-web.json deploy/xboct-log.service deploy/xboct-log.env.example deploy/Caddyfile.example deploy/nginx.conf.example; do
	[[ -e "$SOURCE/$file" ]] || fail "release is missing $file"
done
MANIFEST=$(cat "$SOURCE/web/xboct-log-web.json")
APP_NAME=$(manifest_value app "$MANIFEST")
MANIFEST_VERSION=$(manifest_value version "$MANIFEST")
[[ $APP_NAME == xboct-log ]] || fail "web manifest belongs to $APP_NAME"
if [[ -z $VERSION ]]; then
	VERSION=$MANIFEST_VERSION
fi
[[ $VERSION =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "invalid release version: $VERSION"
[[ $MANIFEST_VERSION == "$VERSION" ]] || fail "release version $VERSION does not match web manifest $MANIFEST_VERSION"
TARGET=$RELEASES_DIR/$VERSION
[[ ! -e $TARGET ]] || fail "release $VERSION is already installed"

ensure_identity() {
	if ! getent group "$SERVICE_GROUP" >/dev/null; then
		groupadd --system "$SERVICE_GROUP"
	fi
	if ! id -u "$SERVICE_USER" >/dev/null 2>&1; then
		local shell
		shell=$(command -v nologin || echo /usr/sbin/nologin)
		useradd --system --gid "$SERVICE_GROUP" --home-dir "$DATA_DIR" --shell "$shell" "$SERVICE_USER"
	fi
	install -d -m 0755 -o root -g root "$APP_ROOT" "$RELEASES_DIR" "$ETC_DIR"
	install -d -m 0750 -o "$SERVICE_USER" -g "$SERVICE_GROUP" "$DATA_DIR"
}

copy_release() {
	local temp="$RELEASES_DIR/.$VERSION.tmp.$$"
	rm -rf "$temp"
	cp -a "$SOURCE" "$temp"
	find "$temp" -type d -exec chmod 0755 {} +
	find "$temp" -type f -exec chmod 0644 {} +
	chmod 0755 "$temp/xboct-log"
	chown -R root:root "$temp"
	mv "$temp" "$TARGET"
}

switch_link() {
	local target=$1
	LINK_TMP=$APP_ROOT/.current.tmp.$$
	rm -f "$LINK_TMP"
	ln -s "$target" "$LINK_TMP"
	mv -Tf "$LINK_TMP" "$CURRENT_LINK"
	LINK_TMP=""
}

write_env() {
	local temp=$ENV_FILE.tmp.$$
	printf 'XBOCT_LOG_PORT=%s\nXBOCT_LOG_DATA=%s\nXBOCT_LOG_PUBLIC_URL=https://%s\n' "$PORT" "$DATA_DIR" "$DOMAIN" >"$temp"
	chmod 0640 "$temp"
	chown root:"$SERVICE_GROUP" "$temp"
	mv -f "$temp" "$ENV_FILE"
}

install_unit() {
	UNIT_TMP=$UNIT_FILE.tmp.$$
	install -m 0644 -o root -g root "$SOURCE/deploy/xboct-log.service" "$UNIT_TMP"
	mv -f "$UNIT_TMP" "$UNIT_FILE"
	UNIT_TMP=""
	systemctl daemon-reload
}

wait_health() {
	local expected=$1
	local body compact
	for _ in {1..30}; do
		if body=$(curl -fsS --max-time 2 "http://127.0.0.1:${PORT}/api/health" 2>/dev/null); then
			compact=$(printf '%s' "$body" | tr -d '[:space:]')
			if [[ $compact == *'"ok":true'* && $compact == *'"app":"xboct-log"'* && $compact == *"\"version\":\"$expected\""* ]]; then
				return 0
			fi
		fi
		sleep 1
	done
	return 1
}

configure_caddy() {
	local target=/etc/caddy/conf.d/xboct-log.caddy
	local main=/etc/caddy/Caddyfile
	local text previous_target="" previous_main="" created_main=0
	install -d -m 0755 -o root -g root /etc/caddy/conf.d
	text=$(cat "$SOURCE/deploy/Caddyfile.example")
	text=${text//'{$XBOCT_LOG_PUBLIC_HOST}'/$DOMAIN}
	text=${text//'{$XBOCT_LOG_PORT}'/$PORT}
	if [[ -f $target ]]; then
		cp -a "$target" "$TMP/caddy-target.previous"
		previous_target=$TMP/caddy-target.previous
	fi
	local temp=$target.tmp.$$
	printf '%s\n' "$text" >"$temp"
	chmod 0644 "$temp"
	mv -f "$temp" "$target"
	if [[ -f $main ]]; then
		cp -a "$main" "$TMP/caddy-main.previous"
		previous_main=$TMP/caddy-main.previous
	else
		created_main=1
	fi
	if ! grep -Eq "^[[:space:]]*import[[:space:]]+(/etc/caddy/conf\.d/\*\.caddy|/etc/caddy/conf\.d/\*|$target)[[:space:]]*$" "$main" 2>/dev/null; then
		printf '\n# NOTE: xboct-log managed import\nimport %s\n' "$target" >>"$main"
	fi
	if ! caddy validate --config "$main" --adapter caddyfile >/dev/null; then
		if [[ -n $previous_target ]]; then mv -f "$previous_target" "$target"; else rm -f "$target"; fi
		if [[ -n $previous_main ]]; then mv -f "$previous_main" "$main"; elif ((created_main)); then rm -f "$main"; fi
		fail "caddy rejected the generated configuration"
	fi
	if ! systemctl enable caddy >/dev/null 2>&1 || ! systemctl reload-or-restart caddy; then
		if [[ -n $previous_target ]]; then mv -f "$previous_target" "$target"; else rm -f "$target"; fi
		if [[ -n $previous_main ]]; then mv -f "$previous_main" "$main"; elif ((created_main)); then rm -f "$main"; fi
		systemctl reload-or-restart caddy >/dev/null 2>&1 || true
		fail "cannot start or reload caddy"
	fi
}

configure_nginx() {
	local target=/etc/nginx/conf.d/xboct-log.conf
	local text previous="" effective=""
	install -d -m 0755 -o root -g root /etc/nginx/conf.d
	text=$(cat "$SOURCE/deploy/nginx.conf.example")
	text=${text//@DOMAIN@/$DOMAIN}
	text=${text//@PORT@/$PORT}
	text=${text//@TLS_CERT@/$TLS_CERT}
	text=${text//@TLS_KEY@/$TLS_KEY}
	if [[ -f $target ]]; then
		cp -a "$target" "$TMP/nginx.previous"
		previous=$TMP/nginx.previous
	fi
	local temp=$target.tmp.$$
	printf '%s\n' "$text" >"$temp"
	chmod 0644 "$temp"
	mv -f "$temp" "$target"
	if ! nginx -t; then
		if [[ -n $previous ]]; then mv -f "$previous" "$target"; else rm -f "$target"; fi
		fail "nginx rejected the generated configuration"
	fi
	effective=$(nginx -T 2>/dev/null || true)
	if [[ $effective != *"# configuration file $target:"* ]]; then
		if [[ -n $previous ]]; then mv -f "$previous" "$target"; else rm -f "$target"; fi
		fail "nginx main configuration does not include $target"
	fi
	if ! systemctl enable nginx >/dev/null 2>&1 || ! systemctl reload-or-restart nginx; then
		if [[ -n $previous ]]; then mv -f "$previous" "$target"; else rm -f "$target"; fi
		nginx -t >/dev/null 2>&1 && systemctl reload-or-restart nginx >/dev/null 2>&1 || true
		fail "cannot start or reload nginx"
	fi
}

configure_proxy() {
	if [[ $PROXY == caddy ]]; then
		configure_caddy
	elif [[ $PROXY == nginx ]]; then
		configure_nginx
	fi
}

rollback_upgrade() {
	systemctl stop "$SERVICE_NAME" >/dev/null 2>&1 || true
	switch_link "$OLD_RELEASE"
	if [[ -n $UNIT_BACKUP && -f $UNIT_BACKUP ]]; then
		install -m 0644 -o root -g root "$UNIT_BACKUP" "$UNIT_FILE"
		systemctl daemon-reload
	fi
	if [[ -e $DATA_DIR ]]; then
		mv "$DATA_DIR" "$DATA_DIR.failed.$$"
	fi
	if ! tar -C "$(dirname "$DATA_DIR")" -xzf "$SNAPSHOT" "$(basename "$DATA_DIR")"; then
		echo "install.sh: cannot restore data snapshot $SNAPSHOT; failed data is at $DATA_DIR.failed.$$" >&2
		return 1
	fi
	chown -R "$SERVICE_USER:$SERVICE_GROUP" "$DATA_DIR"
	chmod 0750 "$DATA_DIR"
	systemctl start "$SERVICE_NAME" || return 1
	wait_health "$OLD_VERSION"
}

if [[ $MODE == install ]]; then
	ensure_identity
	copy_release
	if ! runuser -u "$SERVICE_USER" -- "$TARGET/xboct-log" user add "$ADMIN" --admin --data "$DATA_DIR"; then
		rm -rf "$TARGET"
		fail "cannot create the administrator"
	fi
	write_env
	switch_link "$TARGET"
	install_unit
	systemctl enable "$SERVICE_NAME" >/dev/null 2>&1
	systemctl restart "$SERVICE_NAME"
	if ! wait_health "$VERSION"; then
		systemctl stop "$SERVICE_NAME" >/dev/null 2>&1 || true
		journalctl -u "$SERVICE_NAME" -n 50 --no-pager >&2 || true
		fail "service did not become healthy"
	fi
	configure_proxy
	echo "installed xboct-log $VERSION"
	echo "data: $DATA_DIR"
	echo "logs: journalctl -u $SERVICE_NAME and $DATA_DIR/logs/xboct-log.log"
	if [[ $PROXY != none ]]; then echo "proxy: $PROXY"; fi
else
	ensure_identity
	copy_release
	systemctl stop "$SERVICE_NAME"
	install -d -m 0700 -o root -g root "$BACKUP_DIR"
	STAMP=$(date -u +%Y%m%dT%H%M%SZ)
	SNAPSHOT=$BACKUP_DIR/data-$OLD_VERSION-$STAMP.tar.gz
	(
		umask 077
		tar -C "$(dirname "$DATA_DIR")" -czf "$SNAPSHOT" "$(basename "$DATA_DIR")"
	) || {
		systemctl start "$SERVICE_NAME" >/dev/null 2>&1 || true
		rm -rf "$TARGET"
		fail "cannot snapshot $DATA_DIR; the old service was started again"
	}
	if [[ -f $UNIT_FILE ]]; then
		cp -a "$UNIT_FILE" "$TMP/unit.previous"
		UNIT_BACKUP=$TMP/unit.previous
	fi
	if ! switch_link "$TARGET" || ! install_unit || ! systemctl enable "$SERVICE_NAME" >/dev/null 2>&1 || ! systemctl start "$SERVICE_NAME" || ! wait_health "$VERSION"; then
		if rollback_upgrade; then
			fail "upgrade to $VERSION failed; rolled back to $OLD_VERSION; snapshot: $SNAPSHOT"
		else
			fail "upgrade to $VERSION failed and rollback failed; snapshot: $SNAPSHOT"
		fi
	fi
	configure_proxy
	echo "upgraded xboct-log $OLD_VERSION -> $VERSION"
	echo "snapshot: $SNAPSHOT"
	if [[ $PROXY != none ]]; then echo "proxy: $PROXY"; fi
fi
