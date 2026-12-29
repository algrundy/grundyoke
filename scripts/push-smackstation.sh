#!/bin/sh
# Push a committed branch to Smackstation, build it, back up the state and
# restart `grundyoke serve`. Run from the Mac:
#   scripts/push-smackstation.sh [branch]      (default: the current branch)
# SMACKSTATION_USER and SMACKSTATION_HOST override smackman@192.168.0.73.
set -eu

cd "$(dirname "$0")/.."
branch=${1:-$(git branch --show-current)}
[ -n "$branch" ] || { echo "No branch checked out. Name one." >&2; exit 1; }
sha=$(git rev-parse --verify --quiet "refs/heads/$branch") ||
    { echo "No local branch named $branch." >&2; exit 1; }
if [ "$branch" = "$(git branch --show-current)" ] && [ -n "$(git status --porcelain)" ]; then
    git status --short >&2
    echo "Uncommitted changes would be left behind. Commit or stash them first." >&2
    exit 1
fi
remote="${SMACKSTATION_USER:-smackman}@${SMACKSTATION_HOST:-192.168.0.73}"

echo "Pushing $branch ($(git rev-parse --short "$sha")) to $remote"
git push "$remote:grundycraft/grundyoke" "+$sha:refs/heads/incoming" || {
    echo "Push failed. If Smackstation is asleep, wake it with ./run-grundyoke.py." >&2
    exit 1
}

ssh "$remote" sh -s -- "$sha" <<'REMOTE'
set -eu
sha=$1
cd "$HOME/grundycraft/grundyoke"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

if curl --noproxy '*' -s --max-time 2 http://127.0.0.1:4810/health | grep -q '"busy":true'; then
    echo "A run is active. Try again when it finishes." >&2
    exit 1
fi
if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
    git status --short >&2
    echo "Smackstation has local edits. Stash them there first." >&2
    exit 1
fi
git checkout --quiet --detach "$sha"

# Keep the box awake through the build, where logind allows it.
awake=
if systemd-inhibit --what=sleep --mode=block true 2>/dev/null; then
    awake='systemd-inhibit --what=sleep --mode=block --why=grundyoke-deploy'
fi
echo "Building"
DUCKDB_DOWNLOAD_LIB=1 $awake cargo build --locked -p grundyoke

# Stopped first so the copy is consistent; migrations are one-way.
systemctl --user stop grundyoke-serve.service
state="$HOME/.local/state/grundyoke/remote-verify"
if [ -d "$state" ]; then
    backup="$state.backup-$(date +%Y%m%d-%H%M%S)"
    cp -a --reflink=auto "$state" "$backup"
    echo "State backed up to $backup"
fi
$awake sh scripts/smackstation/install-serve.sh
systemctl --user is-active --quiet grundyoke-serve.service ||
    { echo "serve did not start: journalctl --user -u grundyoke-serve -n 50" >&2; exit 1; }
echo "Deployed $(git rev-parse --short HEAD)"
REMOTE
