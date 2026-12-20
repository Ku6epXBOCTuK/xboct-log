#!/usr/bin/env bash
set -euo pipefail

SERVICE_NAME=xboct-log-demo
SERVICE_USER=xboct-log-demo
SERVICE_GROUP=xboct-log-demo
DATA_ROOT=/var/lib/xboct-log-demo
DATA_DIR=$DATA_ROOT/data
PRISTINE_DIR=$DATA_ROOT/pristine
ENV_FILE=/etc/xboct-log-demo/xboct-log-demo.env
LOCK_FILE=/run/lock/xboct-log-demo-reset.lock

log() {
	printf '%s %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$*"
}

fail() {
	log "reset failed: $*"
	exit 1
}

[[ $(id -u) -eq 0 ]] || fail "run as root"
[[ -d $PRISTINE_DIR ]] || fail "missing pristine folder: $PRISTINE_DIR"
[[ -f $PRISTINE_DIR/xboct-log.db ]] || fail "pristine data has no xboct-log.db"
[[ -f $PRISTINE_DIR/auth.db ]] || fail "pristine data has no auth.db"
[[ -d $PRISTINE_DIR/media ]] || fail "pristine data has no media folder"

PORT=$(grep -E '^XBOCT_LOG_PORT=' "$ENV_FILE" 2>/dev/null | tail -n 1 || true)
PORT=${PORT#*=}
[[ $PORT =~ ^[0-9]+$ ]] && ((PORT >= 1 && PORT <= 65535)) || fail "cannot read XBOCT_LOG_PORT from $ENV_FILE"

mkdir -p /run/lock
exec 9>"$LOCK_FILE"
flock -n 9 || {
	log "another reset is running"
	exit 0
}

HEALTH_URL=http://127.0.0.1:$PORT/api/health

wait_health() {
	local body compact
	for _ in {1..30}; do
		if body=$(curl -fsS --max-time 2 "$HEALTH_URL" 2>/dev/null); then
			compact=$(printf '%s' "$body" | tr -d '[:space:]')
			if [[ $compact == *'"ok":true'* && $compact == *'"app":"xboct-log"'* ]]; then
				return 0
			fi
		fi
		sleep 1
	done
	return 1
}

STAGE=$DATA_ROOT/.data.next.$$
PREVIOUS=$DATA_ROOT/.data.previous.$$
FAILED=$DATA_ROOT/.data.failed.$$
cleanup() {
	rm -rf "$STAGE"
}
trap cleanup EXIT

rm -rf "$STAGE"
install -d -m 0750 -o "$SERVICE_USER" -g "$SERVICE_GROUP" "$STAGE"
cp -a "$PRISTINE_DIR/." "$STAGE/"
chown -R "$SERVICE_USER:$SERVICE_GROUP" "$STAGE"
chmod 0750 "$STAGE"

systemctl stop "$SERVICE_NAME" || fail "cannot stop $SERVICE_NAME"

if [[ -d $DATA_DIR/logs ]]; then
	rm -rf "$STAGE/logs"
	cp -a "$DATA_DIR/logs" "$STAGE/logs"
	chown -R "$SERVICE_USER:$SERVICE_GROUP" "$STAGE/logs"
fi

if ! mv "$DATA_DIR" "$PREVIOUS"; then
	systemctl start "$SERVICE_NAME" >/dev/null 2>&1 || true
	fail "cannot move current data aside"
fi
if ! mv "$STAGE" "$DATA_DIR"; then
	mv "$PREVIOUS" "$DATA_DIR" || true
	systemctl start "$SERVICE_NAME" >/dev/null 2>&1 || true
	fail "cannot place fresh data"
fi

if ! systemctl start "$SERVICE_NAME" || ! wait_health; then
	log "fresh data did not become healthy; restoring previous data"
	systemctl stop "$SERVICE_NAME" >/dev/null 2>&1 || true
	rm -rf "$FAILED"
	mv "$DATA_DIR" "$FAILED" || true
	if ! mv "$PREVIOUS" "$DATA_DIR"; then
		fail "cannot restore previous data; failed copy is in $FAILED"
	fi
	systemctl start "$SERVICE_NAME" >/dev/null 2>&1 || true
	wait_health || log "previous data did not become healthy"
	fail "fresh data failed the health check"
fi

rm -rf "$PREVIOUS"
log "reset complete: data restored from $PRISTINE_DIR"
