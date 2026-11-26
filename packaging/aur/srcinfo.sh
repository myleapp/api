#!/usr/bin/env bash
#
# Write DIR/.SRCINFO from DIR/PKGBUILD with makepkg --printsrcinfo, in a pinned Arch Linux container (makepkg runs
# as an unprivileged user; nothing is downloaded or built). The AUR refuses a push whose .SRCINFO is stale.
#
#   packaging/aur/srcinfo.sh aur/
set -euo pipefail

ARCH_IMAGE=archlinux:base-devel@sha256:fa2d4ce3310ddd90a4208e5168be8ad367da5129af1245f38fd2d803bcbe3239

[ $# -eq 1 ] && [ -f "$1/PKGBUILD" ] || { echo "usage: $0 DIR (holding a PKGBUILD)" >&2; exit 2; }
dir=$(cd "$1" && pwd)
docker run --rm --network none -v "$dir/PKGBUILD:/in/PKGBUILD:ro" "$ARCH_IMAGE" sh -euc '
  useradd -m builder >/dev/null
  install -o builder -d /home/builder/pkg && cp /in/PKGBUILD /home/builder/pkg/
  cd /home/builder/pkg && su builder -c "makepkg --printsrcinfo"' >"$dir/.SRCINFO"
echo "srcinfo: $dir/.SRCINFO"
