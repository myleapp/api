#!/usr/bin/env bash
# The whole check of the PHP SDK, in Docker (nothing to install but Docker; nothing written outside sdk/php):
# composer install (locked) → PHPStan level max → PHPUnit. Runs from any directory; exits non-zero on failure.
#
#   sdk/php/test.sh
set -euo pipefail

PHP_IMAGE="php:8.2.35-cli"
COMPOSER_IMAGE="composer:2.11.0"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
user="$(id -u):$(id -g)"

run() { # image, command…
  local image="$1"
  shift
  docker run --rm --cpus 3 --user "$user" -v "$here":/app -w /app \
    -e HOME=/app/.composer -e COMPOSER_HOME=/app/.composer -e COMPOSER_CACHE_DIR=/app/.composer/cache \
    "$image" "$@"
}

echo "== composer install ($COMPOSER_IMAGE)"
run "$COMPOSER_IMAGE" composer install --no-interaction --no-progress --prefer-dist
run "$COMPOSER_IMAGE" composer validate --no-check-publish --no-interaction
echo "== phpstan + phpunit ($PHP_IMAGE)"
run "$PHP_IMAGE" sh -c 'vendor/bin/phpstan analyse --no-progress --memory-limit=1G && vendor/bin/phpunit'
