#!/usr/bin/env bash
#
# The packages' own checks, as the Myle monorepo runs them before a release (its scripts/sdk-check.sh --full), then
# what each registry will be handed, built but not uploaded. The release workflow runs one part per job
# (.github/workflows/checks.yml).
#
# What runs here is what can run outside the monorepo: strict type checks of every package, the generated tests
# (every operation of the document through the Rust SDK, its rustdoc examples), any test file a package carries, a
# smoke run of the CLI, and the packaging. The SDKs' hand-written behavior tests (retries, pagination, idempotency…)
# are written against operations that are not all released: they run in the monorepo, on the same runtime code,
# before each release (scripts/sdk-check.sh --full).
#
#   scripts/check.sh                       # every part
#   scripts/check.sh typescript python     # some: typescript, python, mcp, rust, go, java, scala, php, csharp, package
#
#   typescript  sdk/typescript: npm ci, tsc strict (package and tests), node:test when there are tests
#   python      sdk/python: uv sync, mypy --strict, pytest when there are tests, import
#   mcp         sdk/mcp: on the local sdk/typescript (the published one may not exist yet), tsc strict, node:test
#   rust        sdk/rust + sdk/cli: cargo test, clippy and rustdoc with warnings denied, the CLI's --help and
#               completions
#   go          sdk/go: gofmt and go build of the package (go.mod's toolchain, fetched by go if older; go vet
#               would read the tests too)
#   java        sdk/java: ./mvnw verify without the tests (javac --release 17 -Xlint:all -Werror), Javadoc (doclint)
#   scala       sdk/scala: sbt +compile +doc without the tests, Scala 3 and 2.13 (Scaladoc: the javadoc jars)
#   php         sdk/php: composer validate --strict, composer install, PHPStan level max on src/
#   csharp      sdk/csharp: dotnet build -warnaserror (the AOT and trim analyzers) of src/Myle
#   package     npm pack --dry-run (both), uv build, cargo publish --workspace --dry-run, dotnet pack, the Maven jars,
#               the Scala bundle (sbt +publish into the local staging directory, then sonaBundle: unsigned, not uploaded)
#
# go, java, scala, php and csharp check the package itself: their test folders hold the monorepo's hand-written
# tests, written against the internal document (above).
#
# Exit: 0 passed, 1 a check failed, 2 a tool is missing.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
parts=("$@")
[ ${#parts[@]} -gt 0 ] || parts=(typescript python mcp rust go java scala php csharp package)
need() { command -v "$1" >/dev/null 2>&1 || { echo "check: $1 is required ($2)" >&2; exit 2; }; }

has() { compgen -G "$1" >/dev/null; }
node_tests() {  # tsc strict on src and test/, then node:test when test/ holds tests
  npm run build
  if has 'test/*.test.ts'; then npm test; else npx --no-install tsc -p tsconfig.test.json --noEmit; fi
}
typescript() {
  need npm "Node >= 20"
  (cd "$root/sdk/typescript" && npm ci --no-audit --no-fund && node_tests)
}
python() {
  need uv "https://docs.astral.sh/uv/"
  (cd "$root/sdk/python" && uv sync --locked &&
    if has 'tests/*.py'; then uv run --locked mypy && uv run --locked pytest; else uv run --locked mypy src; fi &&
    uv run --locked python -c 'import myle; print("import myle:", myle.__name__)')
}
mcp() {
  need npm "Node >= 20"
  # The release's package.json depends on @myleapp/myle at this very version, published in the same run: test
  # against the local copy instead, without touching package.json.
  (cd "$root/sdk/typescript" && npm ci --no-audit --no-fund && npm run build)
  (cd "$root/sdk/mcp" && npm install --no-audit --no-fund --no-save ../typescript && node_tests)
}
rust() {
  need cargo "Rust >= 1.89 with clippy"
  (cd "$root/sdk/rust" && cargo test --workspace --locked &&
    cargo clippy --workspace --all-targets --locked -- -D warnings &&
    RUSTDOCFLAGS=-Dwarnings cargo doc --no-deps --locked -p myle &&
    cargo run --locked --quiet -p myle-cli -- --help >/dev/null &&
    completion=$(cargo run --locked --quiet -p myle-cli -- completion --shell bash) &&
    grep -q "complete -F" <<<"$completion")  # not a pipe into grep -q: it closes early, and the CLI panics
}
# sdk_<part>, not <part>(): a function named go, java or php would hide the command.
sdk_go() {
  [ -f "$root/sdk/go/go.mod" ] || { echo "check: no sdk/go, skipped"; return 0; }
  need go "Go >= 1.21 (go.mod's toolchain is fetched when older)"
  (cd "$root/sdk/go" && unformatted=$(go list -f '{{range .GoFiles}}{{.}} {{end}}' . | xargs gofmt -l) &&
    { [ -z "$unformatted" ] || { echo "gofmt: $unformatted" >&2; exit 1; }; } &&
    go build ./...)
}
# The wrapper downloads Maven from repo.maven.apache.org once per run, without retrying: on GitHub's runners that
# download fails now and then (twice in a row on 2026-11-26, then fine). Three tries, 30 s and 60 s apart, before
# the real command; a broken distribution still fails on its SHA-256 (.mvn/wrapper/maven-wrapper.properties).
mvnw_ready() {
  local i
  for i in 1 2 3; do
    (cd "$root/sdk/java" && ./mvnw --version >/dev/null) && return 0
    [ "$i" -lt 3 ] && { echo "check: the Maven wrapper's download failed, retrying in $((i * 30)) s" >&2; sleep $((i * 30)); }
  done
  return 1
}
sdk_java() {
  [ -f "$root/sdk/java/pom.xml" ] || { echo "check: no sdk/java, skipped"; return 0; }
  need java "a JDK >= 17"
  mvnw_ready
  (cd "$root/sdk/java" && ./mvnw --batch-mode --no-transfer-progress -Dmaven.test.skip=true verify javadoc:javadoc)
}
# One JVM for both Scala versions (`+`); -batch: no prompt, no server.
sbt_batch() { sbt -batch -no-colors "$@"; }
sdk_scala() {
  [ -f "$root/sdk/scala/build.sbt" ] || { echo "check: no sdk/scala, skipped"; return 0; }
  need java "a JDK >= 17"; need sbt "sbt (scripts/setup-sbt.sh)"
  (cd "$root/sdk/scala" && sbt_batch "+compile" "+doc")
}
sdk_php() {
  [ -f "$root/sdk/php/composer.json" ] || { echo "check: no sdk/php, skipped"; return 0; }
  need composer "PHP >= 8.2 and Composer 2"
  (cd "$root/sdk/php" && composer validate --strict && composer install --no-interaction --no-progress &&
    vendor/bin/phpstan analyse --no-progress --level=max src)
}
sdk_csharp() {
  [ -d "$root/sdk/csharp" ] || { echo "check: no sdk/csharp, skipped"; return 0; }
  need dotnet ".NET SDK 8"
  # From the root: sdk/csharp/global.json pins the monorepo's exact SDK, the runner has its own 8.0.x.
  (cd "$root" && dotnet build sdk/csharp/src/Myle/Myle.csproj --configuration Release -warnaserror)
}
package() {
  need npm "Node >= 20"; need uv "https://docs.astral.sh/uv/"; need cargo "Rust >= 1.89"
  (cd "$root/sdk/typescript" && npm ci --no-audit --no-fund && npm run build && npm pack --dry-run)
  (cd "$root/sdk/mcp" && npm install --no-audit --no-fund --no-save ../typescript && npm run build && npm pack --dry-run)
  (cd "$root/sdk/python" && rm -rf dist && uv build && ls -l dist)
  # cargo >= 1.90 packages the workspace in order, myle-cli against the local myle (not on crates.io yet).
  (cd "$root/sdk/rust" && cargo publish --workspace --dry-run --locked)
  if [ -d "$root/sdk/csharp" ]; then
    need dotnet ".NET SDK 8"
    (cd "$root" && rm -rf nupkg && dotnet pack sdk/csharp/src/Myle/Myle.csproj --configuration Release --output nupkg &&
      ls -l nupkg && rm -rf nupkg)
  fi
  if [ -f "$root/sdk/java/pom.xml" ]; then
    need java "a JDK >= 17"
    mvnw_ready
    (cd "$root/sdk/java" && ./mvnw --batch-mode --no-transfer-progress -Dmaven.test.skip=true package && ls -l target/*.jar)
  fi
  if [ -f "$root/sdk/scala/build.sbt" ]; then
    need java "a JDK >= 17"; need sbt "sbt (scripts/setup-sbt.sh)"
    # What the scala release job uploads, minus the signatures: publishTo is sbt's localStaging, a directory
    # (target/sona-staging), and sonaBundle zips it (target/sona-bundle/bundle.zip). Nothing leaves the machine.
    (cd "$root/sdk/scala" && rm -rf target/sona-staging target/sona-bundle && sbt_batch "+publish" sonaBundle &&
      bundle=$(unzip -Z1 target/sona-bundle/bundle.zip) &&
      for artifact in myle-scala_3 myle-scala_2.13; do
        for suffix in '\.jar' '-sources\.jar' '-javadoc\.jar' '\.pom'; do
          grep -Eq "^fr/myleapp/$artifact/[0-9.]+/$artifact-[0-9.]+$suffix\$" <<<"$bundle" ||
            { echo "check: the Scala bundle has no $artifact-X.Y.Z$suffix" >&2; exit 1; }
        done
      done && printf '%s\n' "$bundle" | grep -Ev '\.(md5|sha1)$')
  fi
}

for part in "${parts[@]}"; do
  case "$part" in
    typescript|python|mcp|rust|package) echo "==> check: $part"; "$part" ;;
    go|java|scala|php|csharp) echo "==> check: $part"; "sdk_$part" ;;
    *) echo "usage: $0 [typescript|python|mcp|rust|go|java|scala|php|csharp|package]..." >&2; exit 2 ;;
  esac
done
echo "==> check: ${parts[*]}: passed"
