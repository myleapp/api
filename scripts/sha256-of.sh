#!/usr/bin/env bash
#
# The SHA-256 of one file as a SHA256SUMS lists it (the release's, so that every channel points at the bytes that
# were uploaded, even when a re-run rebuilt the binaries).
#
#   scripts/sha256-of.sh dist/SHA256SUMS myle-0.1.0-universal-apple-darwin.tar.gz
set -euo pipefail

[ $# -eq 2 ] || { echo "usage: $0 SHA256SUMS FILE_NAME" >&2; exit 2; }
sum=$(awk -v f="$2" '$2 == f || $2 == "*" f { print $1 }' "$1")
printf '%s' "$sum" | grep -Eq '^[0-9a-f]{64}$' || { echo "sha256-of: $2 is not listed in $1" >&2; exit 1; }
printf '%s\n' "$sum"
