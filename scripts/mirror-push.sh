#!/usr/bin/env bash
#
# Push one folder of this repository to its read-only mirror, at the mirror's root, and tag it: Go modules and
# Packagist both need the package at a repository root (myleapp/myle-go ← sdk/go, myleapp/myle-php ← sdk/php).
# Each release adds one commit to the mirror's main (the folder's tree, the mirror's previous main as parent), tagged
# like the release. Plain git (commit-tree), no git-subtree.
#
#   GIT_SSH_COMMAND="ssh -i deploy_key …" scripts/mirror-push.sh sdk/go git@github.com:myleapp/myle-go.git v0.3.0
#
# Idempotent: when the mirror already has the tag on the same tree, nothing is done; a tag there on another tree is
# refused, never moved.
set -euo pipefail

[ $# -eq 3 ] || { echo "usage: $0 PREFIX REMOTE_URL TAG" >&2; exit 2; }
prefix=$1 remote=$2 tag=$3
cd "$(dirname "$0")/.."
tree=$(git rev-parse --verify -q "HEAD:$prefix") && [ "$(git cat-file -t "$tree")" = tree ] ||
  { echo "mirror-push: no $prefix in this release" >&2; exit 2; }
safe=$(printf '%s' "$remote" | sed -E 's#//[^@]*@#//#')   # never print the token
export GIT_AUTHOR_NAME=${GIT_AUTHOR_NAME:-Myle release} GIT_AUTHOR_EMAIL=${GIT_AUTHOR_EMAIL:-contact@myleapp.fr}
export GIT_COMMITTER_NAME=${GIT_COMMITTER_NAME:-$GIT_AUTHOR_NAME} GIT_COMMITTER_EMAIL=${GIT_COMMITTER_EMAIL:-$GIT_AUTHOR_EMAIL}

refs=$(git ls-remote "$remote" "refs/heads/main" "refs/tags/$tag")
if printf '%s\n' "$refs" | grep -q "refs/tags/$tag$"; then
  git fetch -q --no-tags "$remote" "+refs/tags/$tag:refs/mirror-push/tag"
  there=$(git rev-parse "refs/mirror-push/tag^{tree}")
  git update-ref -d refs/mirror-push/tag
  [ "$there" = "$tree" ] || { echo "mirror-push: $safe has $tag on another tree than $prefix: refusing to move it" >&2; exit 1; }
  echo "mirror-push: $safe already has $tag with this $prefix: nothing to do"
  exit 0
fi

parent=()
if printf '%s\n' "$refs" | grep -q "refs/heads/main$"; then
  git fetch -q --no-tags "$remote" "+refs/heads/main:refs/mirror-push/main"
  parent=(-p "$(git rev-parse refs/mirror-push/main)")
  git update-ref -d refs/mirror-push/main
fi
date=$(git log -1 --format=%cI HEAD)
commit=$(GIT_AUTHOR_DATE=$date GIT_COMMITTER_DATE=$date git commit-tree "$tree" "${parent[@]}" \
  -m "$tag" -m "$prefix of github.com/myleapp/api at $tag ($(git rev-parse HEAD)). Read-only mirror: see that repository.")
git push -q "$remote" "$commit:refs/heads/main"   # a fast-forward: the previous main is the parent
git push -q "$remote" "$commit:refs/tags/$tag"
echo "mirror-push: $safe main and $tag at $commit"
