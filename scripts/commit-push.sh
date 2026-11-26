#!/usr/bin/env bash
#
# Commit what changed in a clone and push it: the tap, the bucket, the AUR package, the apt/dnf site. Nothing changed:
# nothing pushed (a re-run of the release is a no-op). The clone pushes with its own credentials (the release's
# checkout with the target repository's deploy key).
#
#   scripts/commit-push.sh tap "myle 0.3.0"                     # push HEAD to its branch
#   scripts/commit-push.sh aur "myle-bin 0.3.0" --branch master # push HEAD to master (AUR)
#   scripts/commit-push.sh site "myle 0.3.0" --orphan           # one commit, no history, forced (packages.myleapp.fr:
#                                                               # the binaries would pile up in the history otherwise)
set -euo pipefail

[ $# -ge 2 ] || { echo "usage: $0 DIR MESSAGE [--branch NAME] [--orphan]" >&2; exit 2; }
dir=$1 message=$2; shift 2
branch="" orphan=no
while [ $# -gt 0 ]; do
  case "$1" in
    --branch) branch=$2; shift 2 ;;
    --orphan) orphan=yes; shift ;;
    *) echo "usage: $0 DIR MESSAGE [--branch NAME] [--orphan]" >&2; exit 2 ;;
  esac
done
cd "$dir"

name=${GIT_AUTHOR_NAME:-Myle release} email=${GIT_AUTHOR_EMAIL:-contact@myleapp.fr}
git config user.name "$name"
git config user.email "$email"

branch=${branch:-$(git symbolic-ref --short HEAD 2>/dev/null || echo main)}
git add -A
if git rev-parse -q --verify HEAD >/dev/null && git diff --cached --quiet; then
  echo "commit-push: $dir is up to date: nothing to push"
  exit 0
fi
if [ "$orphan" = yes ]; then
  git checkout -q --orphan commit-push-orphan
  git commit -q -m "$message"
  git push --force origin "HEAD:refs/heads/$branch"
else
  git commit -q -m "$message"
  git push origin "HEAD:refs/heads/$branch"
fi
echo "commit-push: $dir → $branch: $message"
