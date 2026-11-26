#!/usr/bin/env bash
#
# Is this version already on that registry? Prints `yes` or `no`. The release jobs ask before publishing, so that a
# re-run of the workflow (a channel failed, a tag pushed again) skips what is done instead of failing on « version
# exists »: `state=$(scripts/published.sh …)` stops the job (set -e) when the registry cannot tell.
#
#   scripts/published.sh npm @myleapp/myle 0.3.0
#   scripts/published.sh pypi myle 0.3.0
#   scripts/published.sh crates myle-cli 0.3.0
#   scripts/published.sh nuget Myle 0.3.0
#   scripts/published.sh maven fr.myleapp:myle 0.3.0
#   scripts/published.sh scala fr.myleapp:myle-scala 0.3.0     # myle-scala_3 and myle-scala_2.13, both or neither
#   scripts/published.sh packagist myleapp/myle 0.3.0
#   scripts/published.sh go github.com/myleapp/myle-go 0.3.0
#
# Exit: 0 answered (yes / no), 2 cannot tell (network, registry down: the job fails rather than guess; for scala,
# also one Scala version served without the other).
set -euo pipefail

[ $# -eq 3 ] || { echo "usage: $0 npm|pypi|crates|nuget|maven|scala|packagist|go NAME VERSION" >&2; exit 2; }
registry=$1 name=$2 version=$3
ua="myleapp-api-release (https://github.com/myleapp/api)"   # crates.io refuses requests without a User-Agent

# 200 → 0, 404 → 1, anything else (after curl's retries) → 2. The body goes to $2 (default: nowhere).
probe() {
  local code
  code=$(curl -sS -o "${2:-/dev/null}" -w '%{http_code}' --retry 3 --retry-all-errors --max-time 30 -A "$ua" "$1") ||
    return 2
  case "$code" in 200) return 0 ;; 404) return 1 ;; *) echo "published: $1 answered $code" >&2; return 2 ;; esac
}

answer() {  # the probe's status → yes / no, or exit 2
  case "$1" in 0) echo yes ;; 1) echo no ;; *) exit 2 ;; esac
}
set +e
case "$registry" in
  npm) probe "https://registry.npmjs.org/${name/\//%2F}/$version" ;;
  pypi) probe "https://pypi.org/pypi/$name/$version/json" ;;
  crates) probe "https://crates.io/api/v1/crates/$name/$version" ;;
  nuget)
    lower=$(printf '%s' "$name" | tr '[:upper:]' '[:lower:]')
    probe "https://api.nuget.org/v3-flatcontainer/$lower/$version/$lower.nuspec" ;;
  maven)
    group=${name%%:*} artifact=${name#*:}
    probe "https://repo1.maven.org/maven2/${group//.//}/$artifact/$version/$artifact-$version.pom" ;;
  scala)  # the artifact without its Scala suffix; sbt +publishSigned sonaRelease uploads both in one deployment
    group=${name%%:*} artifact=${name#*:}
    case "$artifact" in *_3 | *_2.1[0-9]) echo "published: scala takes the artifact without its Scala suffix" >&2; exit 2 ;; esac
    found=0
    for suffix in _3 _2.13; do  # build.sbt's crossScalaVersions
      probe "https://repo1.maven.org/maven2/${group//.//}/$artifact$suffix/$version/$artifact$suffix-$version.pom"
      case $? in 0) found=$((found + 1)) ;; 1) ;; *) exit 2 ;; esac
    done
    case "$found" in
      2) (exit 0) ;;
      0) (exit 1) ;;
      *) echo "published: only one Scala version of $name $version is on Maven Central (still syncing?)" >&2; exit 2 ;;
    esac ;;
  packagist)  # one file per package listing its versions; 404 while the package is not registered
    body=$(mktemp) && trap 'rm -f "$body"' EXIT
    probe "https://repo.packagist.org/p2/$name.json" "$body"
    status=$?
    [ "$status" -ne 0 ] || grep -Eq "\"version\":\"v?$version\"" "$body" || status=1
    (exit "$status") ;;
  go) probe "https://proxy.golang.org/$(printf '%s' "$name" | sed 's/[A-Z]/!\L&/g')/@v/v$version.info" ;;
  *) echo "published: unknown registry $registry" >&2; exit 2 ;;
esac
answer $?
