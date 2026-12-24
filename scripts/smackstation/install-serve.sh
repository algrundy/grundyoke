#!/bin/sh
# Build Grundyoke and run `grundyoke serve` as a systemd user unit on
# Smackstation (decisions 0014, 0024). Run as smackman, no sudo:
#   sh ~/grundycraft/grundyoke/scripts/smackstation/install-serve.sh
# Re-running rebuilds, updates the unit, and restarts serve (which drains an
# active run first). Lingering must be enabled once, with sudo:
#   sudo loginctl enable-linger smackman
set -eu
repo=$(cd "$(dirname "$0")/../.." && pwd)
cd "$repo"

[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
echo "Building Grundyoke in $repo"
DUCKDB_DOWNLOAD_LIB=1 cargo build --locked -p grundyoke

mkdir -p "$HOME/.config/systemd/user"
install -m 0644 scripts/systemd/grundyoke-serve.service "$HOME/.config/systemd/user/grundyoke-serve.service"
systemctl --user daemon-reload
systemctl --user enable grundyoke-serve.service
systemctl --user restart grundyoke-serve.service

for attempt in 1 2 3 4 5 6 7 8 9 10; do
    curl --noproxy '*' -s --max-time 1 -o /dev/null http://127.0.0.1:4810/health && break
    sleep 1
done
systemctl --user --no-pager --lines=0 status grundyoke-serve.service | head -5
[ "$(loginctl show-user "$USER" -p Linger --value)" = yes ] || \
    echo "Note: lingering is off; serve stops when you log out. Run: sudo loginctl enable-linger $USER"
