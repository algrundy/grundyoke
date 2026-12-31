#!/bin/sh
# Push a committed branch to Smackstation, build it, then install it with sudo,
# which backs up the state and restarts `grundyoke serve`. Run from the Mac:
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

echo "Built $(git rev-parse --short HEAD)"
REMOTE

# A separate connection with a terminal, so sudo can ask for your password.
ssh -t "$remote" 'sudo sh "$HOME/grundycraft/grundyoke/scripts/smackstation/install-serve.sh"'
