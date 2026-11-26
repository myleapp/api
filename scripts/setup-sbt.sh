#!/usr/bin/env bash
#
# The sbt launcher for the Scala SDK's jobs (GitHub's ubuntu-24.04 runners have none): a pinned release of
# github.com/sbt/sbt, checked against its SHA-256 before it is unpacked. The launcher then runs the sbt version of
# sdk/scala/project/build.properties.
#
#   scripts/setup-sbt.sh DIR        # DIR/sbt/bin/sbt; on GitHub Actions, DIR/sbt/bin is added to the PATH
set -euo pipefail

SBT_VERSION=1.13.1   # released 2026-10-28
SBT_SHA256=4a20e36c1642b6d5be34ef641d2ed6c8c0d464e6145283730d5566716e4083be   # sbt-1.13.1.tgz

[ $# -eq 1 ] || { echo "usage: $0 DIR" >&2; exit 2; }
dir=$1
mkdir -p "$dir"
archive="$dir/sbt-$SBT_VERSION.tgz"
curl -fsSL --retry 3 --retry-all-errors -o "$archive" \
  "https://github.com/sbt/sbt/releases/download/v$SBT_VERSION/sbt-$SBT_VERSION.tgz"
printf '%s  %s\n' "$SBT_SHA256" "$archive" | sha256sum -c --quiet - ||
  { echo "setup-sbt: sbt-$SBT_VERSION.tgz does not match its pinned SHA-256" >&2; exit 1; }
rm -rf "$dir/sbt"
tar xzf "$archive" -C "$dir"
rm -f "$archive"
[ -x "$dir/sbt/bin/sbt" ] || { echo "setup-sbt: no sbt/bin/sbt in the archive" >&2; exit 1; }
echo "setup-sbt: the sbt $SBT_VERSION launcher in $dir/sbt/bin"
if [ -n "${GITHUB_PATH:-}" ]; then echo "$dir/sbt/bin" >>"$GITHUB_PATH"; fi
