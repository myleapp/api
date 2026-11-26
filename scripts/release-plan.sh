#!/usr/bin/env bash
#
# The release workflow's plan (its first job): the version from the tag, the packages' versions checked against it,
# and which channels run, as `name=value` lines for $GITHUB_OUTPUT.
#
#   REF_TYPE=tag REF_NAME=v0.3.0 ONLY= SKIP=aur RELEASE_SKIP= scripts/release-plan.sh
#
#   REF_TYPE, REF_NAME  github.ref_type / github.ref_name: a tag vX.Y.Z (a run from a branch is refused)
#   ONLY                channels to run, comma-separated (workflow_dispatch input; empty: every channel)
#   SKIP, RELEASE_SKIP  channels to skip (workflow_dispatch input; the repository variable RELEASE_SKIP)
#   GH_TOKEN            when set, asks GitHub whether the release vX.Y.Z is complete (its SHA256SUMS uploaded):
#                       then the CLI is not rebuilt, and the CLI's channels use what was uploaded
#
# Channels: npm pypi crates nuget maven scala go php cli homebrew scoop aur apt winget. nuget, maven, scala, go and
# php run only when their SDK is in this repository (sdk/csharp, sdk/java, sdk/scala, sdk/go, sdk/php: every snapshot
# made by the monorepo's scripts/publish-api-spec.sh holds them).
set -euo pipefail

cd "$(dirname "$0")/.."
channels=(npm pypi crates nuget maven scala go php cli homebrew scoop aur apt winget)

[ "${REF_TYPE:-}" = tag ] || { echo "release-plan: run from a tag vX.Y.Z, not ${REF_TYPE:-?} ${REF_NAME:-?}" >&2; exit 1; }
printf '%s' "${REF_NAME:-}" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' ||
  { echo "release-plan: $REF_NAME is not a tag vX.Y.Z" >&2; exit 1; }
version=${REF_NAME#v}
scripts/check-versions.sh "$version" >&2

normalize() { printf '%s' "$1" | tr ',' ' ' | tr -s ' ' '\n' | sed '/^$/d'; }
listed() { normalize "$2" | grep -qx "$1"; }
for c in $(normalize "${ONLY:-} ${SKIP:-} ${RELEASE_SKIP:-}"); do
  printf ' %s ' "${channels[*]}" | grep -q " $c " || { echo "release-plan: unknown channel $c (${channels[*]})" >&2; exit 1; }
done

present() {
  case "$1" in
    nuget) [ -f sdk/csharp/src/Myle/Myle.csproj ] ;;
    maven) [ -f sdk/java/pom.xml ] ;;
    scala) [ -f sdk/scala/build.sbt ] ;;
    go) [ -f sdk/go/go.mod ] ;;
    php) [ -f sdk/php/composer.json ] ;;
    *) true ;;
  esac
}

echo "version=$version"
echo "tag=$REF_NAME"
for c in "${channels[@]}"; do
  run=true
  if [ -n "${ONLY:-}" ] && ! listed "$c" "$ONLY"; then run=false; fi
  if listed "$c" "${SKIP:-} ${RELEASE_SKIP:-}"; then run=false; fi
  present "$c" || run=false
  echo "$c=$run"
  echo "release-plan: $c → $run" >&2
done

released=false
if [ -n "${GH_TOKEN:-}" ] && command -v gh >/dev/null 2>&1; then
  if assets=$(gh release view "$REF_NAME" --json assets --jq '.assets[].name' 2>/dev/null); then
    if printf '%s\n' "$assets" | grep -qx SHA256SUMS; then released=true; fi
  fi
fi
echo "cli_released=$released"
echo "release-plan: the GitHub release $REF_NAME is $([ "$released" = true ] && echo complete || echo "not complete (or absent)")" >&2
