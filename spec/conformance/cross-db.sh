#!/usr/bin/env bash
# One SQLite database, filled by one package and read by the other. The four steps of
# spec/conformance/README.md, and the same again with Rust first. Stops at the first failure.
set -euo pipefail

cd "$(dirname "$0")/../.."

PHP_BIN="${PHP_BIN:-php}"
if ! command -v "$PHP_BIN" >/dev/null 2>&1 && [ -x "$HOME/Library/Application Support/Herd/bin/php" ]; then
    PHP_BIN="$HOME/Library/Application Support/Herd/bin/php"
fi
command -v "$PHP_BIN" >/dev/null 2>&1 || {
    printf 'php is not on PATH; set PHP_BIN\n' >&2
    exit 1
}

work="$(mktemp -d "${TMPDIR:-/tmp}/cabinet-cross.XXXXXX")"
export CABINET_TEST_DATABASE="$work/cabinet.sqlite"
printf '== cross-db: %s\n' "$CABINET_TEST_DATABASE"

php_test() { "$PHP_BIN" vendor/bin/phpunit --no-coverage --filter "CrossDbTest::$1"; }
rust_test() { cargo test --quiet --features native --test cross_db -- --ignored --exact "$1" --nocapture; }
step() { printf '\n== %s\n' "$1"; }

step '1. PHP migrates the database and fills it'
php_test fill

step '2. Rust reads, changes, and adds to it'
rust_test reads_and_changes_what_php_wrote

step '3. PHP reads the result'
php_test verify

rm -f "$CABINET_TEST_DATABASE"
rm -rf "$work/files"

step '4. Rust migrates the database and fills it'
rust_test writes_for_php

step '5. PHP reads, changes, and adds to it'
php_test change

step '6. Rust reads the result'
rust_test verifies_what_php_changed

printf '\nAll cross-db steps passed.\n'
