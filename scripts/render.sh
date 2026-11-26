#!/usr/bin/env bash
#
# Fill a packaging template: every @NAME@ is replaced by the value given as NAME=value, on stdout.
# A placeholder left without a value is an error (a template and its caller out of step).
#
#   scripts/render.sh packaging/homebrew/myle.rb.in VERSION=0.1.0 SHA256_MACOS=… > Formula/myle.rb
set -euo pipefail

[ $# -ge 1 ] || { echo "usage: $0 TEMPLATE [NAME=value]..." >&2; exit 2; }
template=$1; shift
[ -f "$template" ] || { echo "render: no template $template" >&2; exit 2; }

text=$(cat "$template"; printf x)
text=${text%x}
for pair in "$@"; do
  name=${pair%%=*}
  value=${pair#*=}
  printf '%s' "$name" | grep -Eq '^[A-Z][A-Z0-9_]*$' || { echo "render: bad name in $pair" >&2; exit 2; }
  text=${text//"@$name@"/"$value"}  # quoted: bash 5.2 reads & in a bare replacement
done
if left=$(printf '%s' "$text" | grep -Eo '@[A-Z][A-Z0-9_]*@' | sort -u | tr '\n' ' ') && [ -n "$left" ]; then
  echo "render: $template: no value for $left" >&2
  exit 2
fi
printf '%s' "$text"
