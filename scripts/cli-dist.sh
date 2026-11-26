#!/usr/bin/env bash
#
# The CLI's release archives, from the binaries the build jobs made: one archive per target, the shell completions
# and (once the CLI writes one) the man page in each, and SHA256SUMS. Reproducible: sorted entries, numeric owner 0,
# every mtime at SOURCE_DATE_EPOCH (the tagged commit's time), gzip without a name or a time.
#
#   scripts/cli-dist.sh --version 0.3.0 --bin-dir bin --out dist
#
#   --bin-dir  holds <target>/myle (myle.exe for Windows) for the targets below
#   --host-bin the binary run to write the completions and the man page (default: the Linux x86_64 one)
#
# Writes in --out: myle-<version>-<target>.tar.gz for x86_64-unknown-linux-musl, aarch64-unknown-linux-musl and
# universal-apple-darwin, myle-<version>-x86_64-pc-windows.zip, SHA256SUMS, and share/ (completions, man) for the
# .deb and .rpm (packaging/nfpm). Archives keep the binary at their root: `tar xzf …; install myle /usr/local/bin/`.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
version="" bin_dir="" out="" host_bin=""
while [ $# -gt 0 ]; do
  case "$1" in
    --version) version=$2; shift 2 ;;
    --bin-dir) bin_dir=$2; shift 2 ;;
    --out) out=$2; shift 2 ;;
    --host-bin) host_bin=$2; shift 2 ;;
    *) echo "usage: $0 --version X.Y.Z --bin-dir DIR --out DIR [--host-bin FILE]" >&2; exit 2 ;;
  esac
done
[ -n "$version" ] && [ -n "$bin_dir" ] && [ -n "$out" ] || { echo "cli-dist: --version, --bin-dir and --out are required" >&2; exit 2; }
unix_targets=(x86_64-unknown-linux-musl aarch64-unknown-linux-musl universal-apple-darwin)
windows_target=x86_64-pc-windows
host_bin=${host_bin:-$bin_dir/x86_64-unknown-linux-musl/myle}
for t in "${unix_targets[@]}"; do [ -f "$bin_dir/$t/myle" ] || { echo "cli-dist: missing $bin_dir/$t/myle" >&2; exit 2; }; done
[ -f "$bin_dir/$windows_target/myle.exe" ] || { echo "cli-dist: missing $bin_dir/$windows_target/myle.exe" >&2; exit 2; }
chmod +x "$host_bin"
"$host_bin" --version | grep -q " $version" || { echo "cli-dist: $host_bin is not version $version ($("$host_bin" --version))" >&2; exit 2; }
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git -C "$root" log -1 --format=%ct 2>/dev/null || date +%s)}

rm -rf "$out" && mkdir -p "$out/share/completions"
out=$(cd "$out" && pwd)

# Completions: `myle completion --shell <shell>` (the same script whatever the target).
"$host_bin" completion --shell bash >"$out/share/completions/myle.bash"
"$host_bin" completion --shell zsh >"$out/share/completions/_myle"
"$host_bin" completion --shell fish >"$out/share/completions/myle.fish"
"$host_bin" completion --shell powershell >"$out/share/completions/_myle.ps1"
"$host_bin" completion --shell elvish >"$out/share/completions/myle.elv"
# The man page: hook for a `myle man` command (clap_mangen), shipped as soon as the CLI has one.
if "$host_bin" man --help >/dev/null 2>&1; then
  mkdir -p "$out/share/man/man1"
  "$host_bin" man >"$out/share/man/man1/myle.1"
  echo "cli-dist: man page written by \`myle man\`"
else
  echo "cli-dist: the CLI has no \`myle man\` command yet: no man page"
fi

stage() {  # stage DIR TARGET BINARY_NAME: the archive's content
  mkdir -p "$1/completions"
  install -m 0755 "$bin_dir/$2/$3" "$1/$3"
  install -m 0644 "$root/LICENSE" "$1/LICENSE"
  install -m 0644 "$root/sdk/cli/README.md" "$1/README.md"
  cp "$out/share/completions/"* "$1/completions/"
  if [ -d "$out/share/man" ]; then mkdir -p "$1/man" && cp "$out/share/man/man1/myle.1" "$1/man/"; fi
  find "$1" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +
}
work=$(mktemp -d "${TMPDIR:-/tmp}/cli-dist.XXXXXX")
trap 'rm -rf "$work"' EXIT

for t in "${unix_targets[@]}"; do
  stage "$work/$t" "$t" myle
  (cd "$work/$t" && find . -mindepth 1 -printf '%P\n' | LC_ALL=C sort |
    tar --create --no-recursion --owner=0 --group=0 --numeric-owner --format=gnu --files-from=- |
    gzip -9n >"$out/myle-$version-$t.tar.gz")
done
stage "$work/$windows_target" "$windows_target" myle.exe
rm -f "$work/$windows_target/completions/myle.bash" "$work/$windows_target/completions/_myle" \
  "$work/$windows_target/completions/myle.fish" "$work/$windows_target/completions/myle.elv"
rm -rf "$work/$windows_target/man"
# zip through Python's zipfile (everywhere python3 is): sorted entries, every time at SOURCE_DATE_EPOCH.
python3 - "$work/$windows_target" "$out/myle-$version-$windows_target.zip" <<'PY'
import os, sys, time, zipfile
src, dest = sys.argv[1], sys.argv[2]
stamp = time.gmtime(int(os.environ["SOURCE_DATE_EPOCH"]))[:6]
entries = sorted(os.path.relpath(os.path.join(d, n), src) for d, dirs, files in os.walk(src) for n in dirs + files)
with zipfile.ZipFile(dest, "w") as z:
    for rel in entries:
        path = os.path.join(src, rel)
        info = zipfile.ZipInfo(rel + "/" if os.path.isdir(path) else rel, stamp)
        info.create_system = 3  # Unix: keep the modes below
        if os.path.isdir(path):
            info.external_attr = (0o40755 << 16) | 0x10
            z.writestr(info, b"")
        else:
            info.external_attr = (0o100755 if rel.endswith(".exe") else 0o100644) << 16
            info.compress_type = zipfile.ZIP_DEFLATED
            with open(path, "rb") as f:
                z.writestr(info, f.read(), compresslevel=9)
PY

(cd "$out" && sha256sum -- *.tar.gz *.zip >SHA256SUMS)
echo "cli-dist: $out"
cat "$out/SHA256SUMS"
