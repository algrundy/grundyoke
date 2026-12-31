#!/bin/sh
# Copy the server's bearer token to this Mac. Run once after installing the
# service, and again if the token is replaced:
#   scripts/fetch-smackstation-token.sh
# sudo on Smackstation asks for your password. The token is never printed.
# SMACKSTATION_USER and SMACKSTATION_HOST override smackman@192.168.0.73.
set -eu
remote="${SMACKSTATION_USER:-smackman}@${SMACKSTATION_HOST:-192.168.0.73}"
dest="$HOME/.config/grundyoke/smackstation.token"

mkdir -p "$(dirname "$dest")"
chmod 700 "$(dirname "$dest")"
umask 077
trap 'ssh "$remote" "rm -f .grundyoke-token" || true' EXIT
ssh -t "$remote" 'sudo install -m 0600 -o "$USER" /var/lib/grundyoke/state/serve.token "$HOME/.grundyoke-token"'
scp -q "$remote:.grundyoke-token" "$dest"
chmod 600 "$dest"
echo "Token saved to $dest"
