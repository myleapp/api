#!/usr/bin/env bash
#
# The apt and dnf repository of packages.myleapp.fr (GitHub Pages of myleapp/packages): add the new .deb and .rpm
# files, keep the newest few versions, regenerate the indexes and sign them.
#
#   packaging/repo/build-repo.sh --site packages/ --incoming dist/linux [--keep 5] [--key FINGERPRINT]
#
# Needs gpg with the repository's secret key imported (the workflow imports PACKAGES_GPG_PRIVATE_KEY; --key picks it
# when the keyring holds several), apt-ftparchive (apt-utils) and createrepo_c. Writes, in --site:
#
#   deb/pool/main/m/myle/*.deb    deb/dists/stable/{Release,InRelease,Release.gpg}, main/binary-{amd64,arm64}/Packages(.gz)
#   rpm/*.rpm                     rpm/repodata/ (repomd.xml signed: repomd.xml.asc), rpm/myle.repo
#   myle.asc, myle.gpg            the public key, armored and binary (apt's signed-by)
#   index.html, CNAME, .nojekyll  the install page (packaging/repo/index.html.in)
#
# The site is rebuilt from its own files plus the incoming ones: nothing else is needed, and a re-run with the same
# packages gives the same indexes.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
site="" incoming="" keep=5 key=""
while [ $# -gt 0 ]; do
  case "$1" in
    --site) site=$2; shift 2 ;;
    --incoming) incoming=$2; shift 2 ;;
    --keep) keep=$2; shift 2 ;;
    --key) key=$2; shift 2 ;;
    *) echo "usage: $0 --site DIR --incoming DIR [--keep N] [--key FINGERPRINT]" >&2; exit 2 ;;
  esac
done
[ -n "$site" ] && [ -n "$incoming" ] || { echo "usage: $0 --site DIR --incoming DIR [--keep N] [--key FINGERPRINT]" >&2; exit 2; }
for tool in gpg apt-ftparchive createrepo_c; do
  command -v "$tool" >/dev/null 2>&1 || { echo "build-repo: $tool is required" >&2; exit 2; }
done
if [ -z "$key" ]; then
  key=$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1 == "fpr" { print $10; exit }')
fi
[ -n "$key" ] || { echo "build-repo: no secret key in the keyring" >&2; exit 2; }
gpg_sign=(gpg --batch --yes --pinentry-mode loopback --local-user "$key")
[ -z "${PACKAGES_GPG_PASSPHRASE:-}" ] || gpg_sign+=(--passphrase-fd 3)
sign() { if [ -n "${PACKAGES_GPG_PASSPHRASE:-}" ]; then "${gpg_sign[@]}" "$@" 3<<<"$PACKAGES_GPG_PASSPHRASE"; else "${gpg_sign[@]}" "$@"; fi; }

mkdir -p "$site/deb/pool/main/m/myle" "$site/rpm"
site=$(cd "$site" && pwd)
pool="$site/deb/pool/main/m/myle"
shopt -s nullglob
debs=("$incoming"/*.deb) rpms=("$incoming"/*.rpm)
[ ${#debs[@]} -gt 0 ] || [ ${#rpms[@]} -gt 0 ] || { echo "build-repo: no .deb or .rpm in $incoming" >&2; exit 2; }
for f in "${debs[@]}"; do cp -f "$f" "$pool/"; done
for f in "${rpms[@]}"; do cp -f "$f" "$site/rpm/"; done

# Keep the newest $keep versions (GitHub Pages: 1 GB per site; nobody installs an old CLI from a repository).
prune() {  # prune DIR SEPARATOR: files are myle<SEP><version>-<release>…, as nFPM names them
  local dir=$1 sep=$2 v
  for v in $(find "$dir" -maxdepth 1 -type f -printf '%f\n' | sed -nE "s/^myle${sep}([^-]+)-.*/\\1/p" | sort -uV | head -n "-$keep"); do
    rm -f -- "$dir/myle${sep}${v}-"*
  done
}
prune "$pool" _
prune "$site/rpm" -

# ---- apt: Packages per architecture, then Release, signed twice (InRelease inline, Release.gpg detached)
dists="$site/deb/dists/stable"
rm -rf "$dists" && mkdir -p "$dists"
(cd "$site/deb" && for arch in amd64 arm64; do
  mkdir -p "dists/stable/main/binary-$arch"
  apt-ftparchive --arch "$arch" packages pool/main >"dists/stable/main/binary-$arch/Packages"
  gzip -9n <"dists/stable/main/binary-$arch/Packages" >"dists/stable/main/binary-$arch/Packages.gz"
done)
apt-ftparchive \
  -o APT::FTPArchive::Release::Origin=Myle -o APT::FTPArchive::Release::Label=Myle \
  -o APT::FTPArchive::Release::Suite=stable -o APT::FTPArchive::Release::Codename=stable \
  -o APT::FTPArchive::Release::Architectures="amd64 arm64" -o APT::FTPArchive::Release::Components=main \
  -o APT::FTPArchive::Release::Description="The Myle CLI (https://developers.myleapp.fr)" \
  release "$dists" >"$site/Release.tmp"
mv "$site/Release.tmp" "$dists/Release"
sign --clearsign --digest-algo SHA512 -o "$dists/InRelease" "$dists/Release"
sign --armor --detach-sign --digest-algo SHA512 -o "$dists/Release.gpg" "$dists/Release"

# ---- dnf: repodata, repomd.xml signed (repo_gpgcheck=1); the packages are signed by nFPM (gpgcheck=1)
rm -rf "$site/rpm/repodata"
createrepo_c --quiet --no-database "$site/rpm"
sign --armor --detach-sign --digest-algo SHA512 -o "$site/rpm/repodata/repomd.xml.asc" "$site/rpm/repodata/repomd.xml"
cp "$here/myle.repo" "$site/rpm/myle.repo"

# ---- the public key, the install page, the Pages settings
gpg --batch --yes --armor --export "$key" >"$site/myle.asc"
gpg --batch --yes --export "$key" >"$site/myle.gpg"
fingerprint=$(gpg --batch --with-colons --fingerprint "$key" | awk -F: '$1 == "fpr" { print $10; exit }')
latest=$(find "$pool" -maxdepth 1 -name 'myle_*.deb' -printf '%f\n' | sed -E 's/^myle_([^-_]+)-.*/\1/' | sort -uV | tail -n 1)
"$here/../../scripts/render.sh" "$here/index.html.in" \
  VERSION="${latest:-none}" FINGERPRINT="$fingerprint" >"$site/index.html"
printf 'packages.myleapp.fr\n' >"$site/CNAME"
: >"$site/.nojekyll"
echo "build-repo: $site (key $fingerprint, newest $latest)"
find "$site/deb/pool" "$site/rpm" -maxdepth 4 -type f \( -name '*.deb' -o -name '*.rpm' \) -printf '  %f\n' | sort
