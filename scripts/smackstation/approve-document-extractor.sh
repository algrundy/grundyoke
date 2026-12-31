#!/bin/sh
# Add and approve the copied document-text release in the server's state. Run
# with sudo on Smackstation; scripts/install-document-extractor.sh does so.
# Running it approves the release: only do so for a build and key you trust.
set -eu
[ "$(id -u)" = 0 ] || { echo "Run with sudo." >&2; exit 1; }
operator_home=$(getent passwd "${SUDO_USER:?run through sudo}" | cut -d: -f6)
from=$operator_home/grundyoke-releases
to=/var/lib/grundyoke/releases
install -d -m 0700 -o grundyoke -g grundyoke "$to" "$to/vextract"
cp -R "$from/document-text/." "$to/vextract/"
cp "$from/document-text.keyring.json" "$to/vextract.keyring.json"
chown -R grundyoke:grundyoke "$to"

admin=/usr/local/bin/grundyoke-admin
if "$admin" source list | grep -q '"vextract"'; then
    echo "Source vextract is already added."
else
    "$admin" source add vextract --dir "$to/vextract" --keyring "$to/vextract.keyring.json"
fi
"$admin" source sync vextract
"$admin" source approve vextract --release vextract.document-text@0.1.0
"$admin" releases
