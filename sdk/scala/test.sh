#!/usr/bin/env bash
# The whole check of the Scala SDK: compile and test on Scala 3 and on Scala 2.13, one after the other.
# Runs from any directory; exits non-zero on the first failure. Every cache stays under sdk/scala/.tools/
# (gitignored): nothing is written to ~/.sbt, ~/.ivy2 or ~/.cache/coursier.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$here"

command -v sbt >/dev/null || { echo "sdk/scala/test.sh: sbt is not installed" >&2; exit 2; }
command -v java >/dev/null || { echo "sdk/scala/test.sh: java (JDK >= 17) is not installed" >&2; exit 2; }

tools="$here/.tools"
# sbt binds a unix socket under java.io.tmpdir, whose path must stay under ~100 characters: a short directory of
# its own (it only holds the socket and a few small temporary files; the build's outputs go to target/).
short_tmp="${TMPDIR:-/tmp}/myle-sbt"
[ ${#short_tmp} -lt 40 ] || short_tmp="/tmp/myle-sbt-$(id -u)"
mkdir -p "$short_tmp"
export COURSIER_CACHE="$tools/coursier"
export COURSIER_ARCHIVE_CACHE="$tools/coursier-arc"
export COURSIER_CONFIG_DIR="$tools/coursier-config"
export SBT_OPTS="-Xmx2g -Xss4m -Dsbt.global.base=$tools/sbt-global -Dsbt.boot.directory=$tools/sbt-boot \
-Dsbt.ivy.home=$tools/ivy2 -Divy.home=$tools/ivy2 -Dsbt.coursier.home=$tools/coursier \
-Dsbt.server.autostart=false -Djava.io.tmpdir=$short_tmp -Dsbt.supershell=false"
unset JAVA_TOOL_OPTIONS

# One JVM; `+` runs the command for each of crossScalaVersions (Scala 3, then 2.13), one after the other.
sbt -batch -no-colors "+test"
