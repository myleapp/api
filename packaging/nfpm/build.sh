#!/usr/bin/env bash
#
# The .deb and .rpm of the CLI for amd64 and arm64, with nFPM (its Docker image, pinned: the same in the workflow and
# on a workstation), from scripts/cli-dist.sh's output and the static Linux binaries.
#
#   packaging/nfpm/build.sh --version 0.3.0 --bin-dir bin --dist dist --out dist/linux
#
# The .rpm files are signed when NFPM_RPM_KEY_FILE (an armored private key) is set, with NFPM_RPM_PASSPHRASE; the
# .deb files are not (apt checks the repository's signature, packaging/repo/build-repo.sh).
set -euo pipefail

NFPM_IMAGE=goreleaser/nfpm:v2.49.0@sha256:9ea46a59c4d055ef7071b22f3520b53e8dad98e18043b2f881b53bd7ffec634e

root=$(cd "$(dirname "$0")/../.." && pwd)
version="" bin_dir="" dist="" out=""
while [ $# -gt 0 ]; do
  case "$1" in
    --version) version=$2; shift 2 ;;
    --bin-dir) bin_dir=$2; shift 2 ;;
    --dist) dist=$2; shift 2 ;;
    --out) out=$2; shift 2 ;;
    *) echo "usage: $0 --version X.Y.Z --bin-dir DIR --dist DIR --out DIR" >&2; exit 2 ;;
  esac
done
[ -n "$version" ] && [ -n "$bin_dir" ] && [ -n "$dist" ] && [ -n "$out" ] || { echo "usage: $0 --version X.Y.Z --bin-dir DIR --dist DIR --out DIR" >&2; exit 2; }
mkdir -p "$out"
bin_dir=$(cd "$bin_dir" && pwd) dist=$(cd "$dist" && pwd) out=$(cd "$out" && pwd)
[ -d "$dist/share/completions" ] || { echo "nfpm: no $dist/share/completions (run scripts/cli-dist.sh first)" >&2; exit 2; }

config_dir=$(mktemp -d "${TMPDIR:-/tmp}/nfpm.XXXXXX")
trap 'rm -rf "$config_dir"' EXIT

key_mount=() key_file="" passphrase=()
if [ -n "${NFPM_RPM_KEY_FILE:-}" ]; then
  key_mount=(-v "$(cd "$(dirname "$NFPM_RPM_KEY_FILE")" && pwd)/$(basename "$NFPM_RPM_KEY_FILE"):/keys/rpm.asc:ro")
  key_file=/keys/rpm.asc passphrase=(-e NFPM_RPM_PASSPHRASE)
fi

for arch in amd64 arm64; do
  case "$arch" in amd64) target=x86_64-unknown-linux-musl ;; arm64) target=aarch64-unknown-linux-musl ;; esac
  [ -f "$bin_dir/$target/myle" ] || { echo "nfpm: missing $bin_dir/$target/myle" >&2; exit 2; }
  # Paths as the container sees them.
  "$root/scripts/render.sh" "$root/packaging/nfpm/nfpm.yaml.in" VERSION="$version" ARCH="$arch" \
    BIN="/bin-dir/$target/myle" SHARE=/dist/share ROOT=/src RPM_KEY_FILE="$key_file" >"$config_dir/$arch.yaml"
  if [ -f "$dist/share/man/man1/myle.1" ]; then
    printf '  - src: /dist/share/man/man1/myle.1\n    dst: /usr/share/man/man1/myle.1\n    file_info:\n      mode: 0644\n' \
      >>"$config_dir/$arch.yaml"
  fi
  for packager in deb rpm; do
    docker run --rm --network none --user "$(id -u):$(id -g)" \
      -v "$root:/src:ro" -v "$bin_dir:/bin-dir:ro" -v "$dist:/dist:ro" -v "$out:/out" -v "$config_dir:/config:ro" \
      "${key_mount[@]}" "${passphrase[@]}" \
      "$NFPM_IMAGE" package --config "/config/$arch.yaml" --packager "$packager" --target /out/
  done
done
ls -l "$out"
