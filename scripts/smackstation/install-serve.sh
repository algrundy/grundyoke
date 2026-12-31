#!/bin/sh
# Install or update `grundyoke serve` on Smackstation as a system service that
# runs under its own Linux user (decision 0046 §4). Build first as yourself,
# then run this with sudo:
#   DUCKDB_DOWNLOAD_LIB=1 cargo build --locked -p grundyoke
#   sudo sh scripts/smackstation/install-serve.sh
# scripts/push-smackstation.sh does both from the Mac. Re-running updates the
# binary and unit after backing up the state.
#
# The first run on a host that has the earlier user unit also moves it: the
# unit is stopped and disabled, its state is copied (never moved), and a new
# bearer token is issued. The old state directory is left untouched.
set -eu

[ "$(uname -s)" = Linux ] ||
    { echo "This installs on Smackstation. From the Mac, run scripts/push-smackstation.sh." >&2; exit 1; }
[ "$(id -u)" = 0 ] || { echo "Run with sudo." >&2; exit 1; }
operator=${SUDO_USER:-}
[ -n "$operator" ] && [ "$operator" != root ] ||
    { echo "Run through sudo from the operator's account." >&2; exit 1; }
operator_home=$(getent passwd "$operator" | cut -d: -f6)
operator_uid=$(id -u "$operator")

repo=$(cd "$(dirname "$0")/../.." && pwd)
binary="$repo/target/debug/grundyoke"
library="$repo/target/debug/deps/libduckdb.so"
for file in "$binary" "$library"; do
    [ -f "$file" ] || { echo "Build first; missing $file" >&2; exit 1; }
done

user=grundyoke
home=/var/lib/grundyoke
state=$home/state
libexec=/usr/local/libexec/grundyoke
unit=grundyoke-serve.service
old_state=$operator_home/.local/state/grundyoke/remote-verify
old_dropins=$operator_home/.config/systemd/user/$unit.d

as_operator() {
    runuser -u "$operator" -- env XDG_RUNTIME_DIR="/run/user/$operator_uid" "$@"
}

# Refuse to interrupt a run. /health needs the bearer token; curl reads the
# header from stdin so the token never appears in a process listing.
busy() {
    for token_file in "$state/serve.token" "$old_state/serve.token"; do
        [ -r "$token_file" ] || continue
        if printf 'Authorization: Bearer %s\n' "$(cat "$token_file")" |
            curl --noproxy '*' -s --max-time 2 -H @- http://127.0.0.1:4810/health |
            grep -q '"busy":true'; then
            return 0
        fi
    done
    return 1
}
if busy; then
    echo "A run is active. Try again when it finishes." >&2
    exit 1
fi

if ! id "$user" >/dev/null 2>&1; then
    useradd --system --user-group --home-dir "$home" --no-create-home \
        --shell /usr/sbin/nologin "$user"
    echo "Created the $user user."
fi
install -d -m 0700 -o "$user" -g "$user" "$home"

# Stop whichever server is running so the state is copied at rest.
systemctl stop "$unit" 2>/dev/null || true
if [ -f "$operator_home/.config/systemd/user/$unit" ]; then
    as_operator systemctl --user disable --now "$unit" ||
        { echo "Could not stop $operator's user unit." >&2; exit 1; }
    # Renamed, not deleted, so nothing can start the old server by mistake.
    mv "$operator_home/.config/systemd/user/$unit" "$operator_home/.config/systemd/user/$unit.replaced"
    as_operator systemctl --user daemon-reload
fi
# Match the program itself: a tmux command line can mention the server long
# after it has exited.
for pid in $(pgrep -u "$operator" -x grundyoke || true); do
    if ps -p "$pid" -o args= | grep -qw serve; then
        echo "$operator still runs a grundyoke server (PID $pid; check tmux ls). Stop it and retry." >&2
        exit 1
    fi
done

if [ -d "$state" ]; then
    backup="$home/state.backup-$(date +%Y%m%d-%H%M%S)"
    cp -a --reflink=auto "$state" "$backup"
    echo "State backed up to $backup"
elif [ -d "$old_state" ]; then
    echo "Copying state from $old_state"
    rm -rf "$state.new"
    cp -a --reflink=auto "$old_state" "$state.new"
    # The operator's programs could read the old token, so a new one is made.
    rm -f "$state.new/serve.token"
    # Component sources point into the operator's home, which the service
    # cannot read. Copy them and record the new location. Links are copied as
    # links, so nothing outside a release directory is pulled in.
    python3 -I - "$state.new/grundyoke.sqlite3" "$home/releases" <<'PY'
import os
import shutil
import sqlite3
import sys

database, releases = sys.argv[1:]
if os.path.exists(database):
    connection = sqlite3.connect(database)
    for name, location in connection.execute(
            "SELECT name, location FROM capability_sources").fetchall():
        target = os.path.join(releases, os.path.basename(name))
        if os.path.isdir(location) and location != target:
            shutil.copytree(location, target, symlinks=True, dirs_exist_ok=True)
            connection.execute(
                "UPDATE capability_sources SET location=? WHERE name=?", (target, name))
            print(f"Component source {name} now reads {target}")
        elif location != target:
            print(f"Component source {name}: {location} is missing; add its files to {target}")
    connection.commit()
    connection.close()
PY
    mv "$state.new" "$state"
fi
chown -R "$user:$user" "$home"
chmod 0700 "$home"
[ -d "$state" ] && chmod 0700 "$state"

install -d -m 0755 "$libexec"
install -m 0755 "$binary" "$libexec/grundyoke"
install -m 0755 "$library" "$libexec/libduckdb.so"
install -m 0755 "$repo/scripts/smackstation/grundyoke-admin" /usr/local/bin/grundyoke-admin
install -m 0644 "$repo/scripts/systemd/$unit" "/etc/systemd/system/$unit"
install -m 0644 "$repo/scripts/smackstation/grundyoke.rules" /etc/polkit-1/rules.d/50-grundyoke.rules

# Carry over only the SEC request identity from the old drop-ins. Copying a
# whole drop-in would let an operator-writable file change a system unit.
dropin=/etc/systemd/system/$unit.d
if [ ! -f "$dropin/sec.conf" ] && [ -d "$old_dropins" ]; then
    identity=$(grep -h -E '^Environment="?SEC_USER_AGENT=' "$old_dropins"/*.conf 2>/dev/null | tail -n 1 || true)
    if [ -n "$identity" ]; then
        install -d -m 0755 "$dropin"
        printf '[Service]\n%s\n' "$identity" >"$dropin/sec.conf"
        chmod 0644 "$dropin/sec.conf"
    fi
fi

# The idle checker reads the server's token (decision 0025).
if [ -f /etc/smackstation/idle.conf ]; then
    sed -i "s|^SERVE_TOKEN_FILE=.*|SERVE_TOKEN_FILE=$state/serve.token|" /etc/smackstation/idle.conf
    install -m 0755 "$repo/scripts/smackstation/idle-suspend.py" /usr/local/libexec/smackstation-idle-suspend
fi

command -v restorecon >/dev/null &&
    restorecon -R "$libexec" /usr/local/bin/grundyoke-admin /etc/polkit-1/rules.d "/etc/systemd/system/$unit" || true
systemctl daemon-reload
systemctl enable "$unit"
systemctl restart "$unit"

for attempt in 1 2 3 4 5 6 7 8 9 10; do
    curl --noproxy '*' -s --max-time 1 -o /dev/null http://127.0.0.1:4810/health && break
    sleep 1
done
systemctl --no-pager --lines=0 status "$unit" | head -5
systemctl is-active --quiet "$unit" ||
    { echo "serve did not start: sudo journalctl -u $unit -n 50" >&2; exit 1; }
echo "grundyoke serve is running as $user."
