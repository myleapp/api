#!/usr/bin/env bash
#
# Is every package of this repository at the version of the release tag, and publishable? Run by the release
# workflow's plan job before anything else: a tag that does not match the packages publishes nothing.
#
#   scripts/check-versions.sh 0.3.0
#
# Checked: sdk/typescript and sdk/mcp (package.json, the MCP server's dependency on @myleapp/myle, no "private"),
# sdk/python (pyproject.toml, no "Private :: Do Not Upload"), sdk/rust + sdk/cli (the workspace version, the CLI's
# `myle = "=X"`, Cargo.lock, no `publish = false`), and the SDKs of pass C when their folder exists: sdk/go
# (version.go), sdk/java (pom.xml, its release profile), sdk/scala (build.sbt staging for Maven Central, sbt-pgp in
# project/plugins.sbt, no publish / skip), sdk/php (src/Version.php),
# sdk/csharp (Myle.csproj, packable).
set -euo pipefail

[ $# -eq 1 ] || { echo "usage: $0 VERSION" >&2; exit 2; }
version=$1
printf '%s' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$' || { echo "check-versions: $version is not X.Y.Z" >&2; exit 2; }
cd "$(dirname "$0")/.."

errors=0
fail() { echo "check-versions: $*" >&2; errors=$((errors + 1)); }
json() { python3 -c 'import json, sys; d = json.load(open(sys.argv[1]))
for k in sys.argv[2].split("."): d = d.get(k) if isinstance(d, dict) else None
print("" if d is None else d)' "$1" "$2"; }

for pkg in sdk/typescript sdk/mcp; do
  [ "$(json "$pkg/package.json" version)" = "$version" ] || fail "$pkg/package.json: version $(json "$pkg/package.json" version), not $version"
  [ -z "$(json "$pkg/package.json" private)" ] || fail "$pkg/package.json is private (the committed 0.0.0-dev copy?)"
done
[ "$(json sdk/mcp/package.json 'dependencies.@myleapp/myle')" = "$version" ] ||
  fail "sdk/mcp depends on @myleapp/myle $(json sdk/mcp/package.json 'dependencies.@myleapp/myle'), not $version"

grep -Eq "^version = \"$version\"$" sdk/python/pyproject.toml || fail "sdk/python/pyproject.toml: not version $version"
! grep -q 'Private :: Do Not Upload' sdk/python/pyproject.toml || fail "sdk/python is marked Private :: Do Not Upload"

grep -Eq "^version = \"$version\"$" sdk/rust/Cargo.toml || fail "sdk/rust/Cargo.toml: workspace version is not $version"
grep -Fq "version = \"=$version\"" sdk/cli/Cargo.toml || fail "sdk/cli/Cargo.toml: myle is not pinned at =$version"
! grep -Eq '^publish = false' sdk/rust/Cargo.toml sdk/cli/Cargo.toml || fail "sdk/rust or sdk/cli has publish = false"
for crate in myle myle-cli; do
  locked=$(awk -v n="$crate" '$0 == "name = \"" n "\"" { getline; print; exit }' sdk/rust/Cargo.lock)
  [ "$locked" = "version = \"$version\"" ] || fail "sdk/rust/Cargo.lock: $crate is ${locked:-absent}, not $version"
done

if [ -f sdk/go/go.mod ]; then
  grep -Fqx "const Version = \"$version\"" sdk/go/version.go || fail "sdk/go/version.go: Version is not $version"
fi
if [ -f sdk/java/pom.xml ]; then
  python3 - "$version" <<'PY' || fail "sdk/java/pom.xml: project version is not $version, or no release profile"
import sys, xml.etree.ElementTree as ET
ns = {"m": "http://maven.apache.org/POM/4.0.0"}
root = ET.parse("sdk/java/pom.xml").getroot()
v = root.find("m:version", ns)
release = [p for p in root.findall("m:profiles/m:profile", ns) if p.findtext("m:id", namespaces=ns) == "release"]
sys.exit(0 if v is not None and v.text == sys.argv[1] and release else 1)
PY
fi
if [ -f sdk/scala/build.sbt ]; then
  grep -Fqx "ThisBuild / version := \"$version\"" sdk/scala/build.sbt || fail "sdk/scala/build.sbt: version is not $version"
  { grep -Fqx "ThisBuild / publishTo := localStaging.value" sdk/scala/build.sbt &&
    ! grep -Eq '^ *publish(Local)? / skip := true' sdk/scala/build.sbt; } ||
    fail "sdk/scala/build.sbt does not publish to the Central Portal's staging (the committed 0.0.0-dev copy?)"
  grep -Fq 'addSbtPlugin("com.github.sbt" % "sbt-pgp" %' sdk/scala/project/plugins.sbt 2>/dev/null ||
    fail "sdk/scala/project/plugins.sbt has no sbt-pgp: nothing would be signed"
fi
if [ -f sdk/php/composer.json ]; then
  grep -Fq "VERSION = '$version';" sdk/php/src/Version.php || fail "sdk/php/src/Version.php: VERSION is not $version"
fi
if [ -d sdk/csharp ]; then
  grep -Fq "<Version>$version</Version>" sdk/csharp/src/Myle/Myle.csproj || fail "sdk/csharp: Myle.csproj is not <Version>$version</Version>"
  ! grep -Fq "<IsPackable>false</IsPackable>" sdk/csharp/src/Myle/Myle.csproj || fail "sdk/csharp: Myle.csproj is not packable"
fi
# Go and PHP publish through their mirrors, tagged vX.Y.Z (Go modules and Packagist read the tag); the version in
# their sources is what the SDK sends as Myle-Client.

[ "$errors" -eq 0 ] || exit 1
echo "check-versions: every package is at $version"
