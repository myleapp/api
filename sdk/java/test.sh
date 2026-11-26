#!/usr/bin/env bash
# The whole check of the Java SDK, from any directory: compiles it (Java 17, javac -Xlint:all -Werror), runs the JUnit
# tests against a local HTTP mock (no network but Maven Central for the first download), and builds the Javadoc with
# doclint. Maven comes from ./mvnw (pinned, SHA-256 checked); every cache stays under sdk/java/.tools/ (gitignored),
# nothing is written to ~/.m2. Exits non-zero on any failure. Extra arguments go to Maven (-Dtest=BehaviorTest…).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

if ! command -v java >/dev/null 2>&1; then
  echo "sdk/java/test.sh: a JDK 17 or newer is required (java not found)" >&2
  exit 1
fi

export MAVEN_USER_HOME="$PWD/.tools/m2"
export MAVEN_OPTS="${MAVEN_OPTS:--Xmx1g -XX:TieredStopAtLevel=1}"
exec ./mvnw --batch-mode --no-transfer-progress \
  -Dmaven.repo.local="$MAVEN_USER_HOME/repository" \
  -Dstyle.color=never \
  verify javadoc:javadoc "$@"
