#!/usr/bin/env bash
#
# The CLI's static Linux binary (musl) for one architecture, cross-compiled in a pinned rust-musl-cross image: the
# same command in the release workflow and on a workstation (Docker only, no Rust toolchain needed on the host).
#
#   scripts/cli-build-linux.sh x86_64 bin      # → bin/x86_64-unknown-linux-musl/myle
#   scripts/cli-build-linux.sh aarch64 bin     # → bin/aarch64-unknown-linux-musl/myle
#
# The crates are downloaded into the Docker volume myle-cargo-registry (kept between runs), the build happens in the
# container (discarded with it), only the binary comes out; CARGO_BUILD_JOBS is passed through. The image's Rust
# (1.96) is above the workspace's rust-version (1.89).
set -euo pipefail

declare -A IMAGES=(
  [x86_64]=ghcr.io/rust-cross/rust-musl-cross:x86_64-musl@sha256:3f1010eb48311dfde5d51f011163451940af34bd317355c4a8652ce6b4b61051
  [aarch64]=ghcr.io/rust-cross/rust-musl-cross:aarch64-musl@sha256:02e790506c5f15a533bc05b3af8719b16a8a2314480f6f0fdc0166432035d9b4
)

[ $# -eq 2 ] || { echo "usage: $0 x86_64|aarch64 OUT_DIR" >&2; exit 2; }
arch=$1
image=${IMAGES[$arch]:-}
[ -n "$image" ] || { echo "cli-build-linux: unknown architecture $arch (x86_64, aarch64)" >&2; exit 2; }
target="$arch-unknown-linux-musl"
root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$2/$target"
out=$(cd "$2/$target" && pwd)

jobs=()
[ -z "${CARGO_BUILD_JOBS:-}" ] || jobs=(-e "CARGO_BUILD_JOBS=$CARGO_BUILD_JOBS")
docker run --rm "${jobs[@]}" \
  -v "$root/sdk:/src/sdk:ro" -v "$out:/out" -v myle-cargo-registry:/root/.cargo/registry \
  -e CARGO_TARGET_DIR=/build/target -e CARGO_TERM_COLOR=never \
  -w /src/sdk/rust "$image" \
  sh -euc "cargo build --release --locked -p myle-cli --target $target
    install -m 0755 /build/target/$target/release/myle /out/myle
    chown $(id -u):$(id -g) /out/myle"
file "$out/myle" 2>/dev/null || true
echo "cli-build-linux: $out/myle"
