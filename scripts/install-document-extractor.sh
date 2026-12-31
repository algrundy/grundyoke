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

ssh "$remote" sh -s <<'REMOTE'
set -eu
repo="$HOME/grundycraft/grundyoke"
grundyoke() {
    LD_LIBRARY_PATH="$repo/target/debug/deps" "$repo/target/debug/grundyoke" \
        --state "$HOME/.local/state/grundyoke/remote-verify" "$@"
}
dir="$HOME/grundyoke-releases"

if grundyoke source list | grep -q '"vextract"'; then
    echo "Source vextract is already added."
else
    grundyoke source add vextract --dir "$dir/document-text" \
        --keyring "$dir/document-text.keyring.json"
fi
grundyoke source sync vextract
grundyoke source approve vextract --release vextract.document-text@0.1.0
grundyoke releases
REMOTE
