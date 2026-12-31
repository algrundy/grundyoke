#!/bin/sh
# Copy the signed document-text release to Smackstation and approve it in the
# state `grundyoke serve` uses (decisions 0028, 0037). Run from the Mac, once:
#   scripts/install-document-extractor.sh [release-dir] [keyring]
# Running it approves the release: only do so for a build and key you trust.
# Later versions of this component must be signed with the same key.
# SMACKSTATION_USER and SMACKSTATION_HOST override smackman@192.168.0.73.
set -eu

cd "$(dirname "$0")/.."
proof=.grundyoke/0028-html-proof
releases=${1:-$proof/full-releases}
keyring=${2:-$proof/keyring.json}
[ -f "$releases/index.json" ] || { echo "No signed release directory at $releases" >&2; exit 1; }
[ -f "$keyring" ] || { echo "No keyring at $keyring" >&2; exit 1; }
remote="${SMACKSTATION_USER:-smackman}@${SMACKSTATION_HOST:-192.168.0.73}"

echo "Copying $releases to $remote"
ssh "$remote" 'mkdir -p "$HOME/grundyoke-releases/document-text"'
scp -qr "$releases/." "$remote:grundyoke-releases/document-text/"
scp -q "$keyring" "$remote:grundyoke-releases/document-text.keyring.json"

# sudo asks for your password on Smackstation.
ssh -t "$remote" 'sudo sh "$HOME/grundycraft/grundyoke/scripts/smackstation/approve-document-extractor.sh"'
