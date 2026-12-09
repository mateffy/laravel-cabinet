#!/usr/bin/env bash
#
# The end-to-end test of the PHP package: a real `testbench serve` process, a real SQLite
# database, real local storage, and real HTTP over TCP. The scenario itself is
# `scenario.php`; this script prepares the run, starts the server, waits for it, runs the
# scenario, and cleans up.
#
#     php/tests/e2e/run.sh              # one run, clean up at the end
#     php/tests/e2e/run.sh --keep       # keep the work directory and print it
#     E2E_REPORT=report.md run.sh       # also write the scenario transcript to a file
#
# It exits non-zero on the first failure and prints what failed.
set -euo pipefail

cd "$(dirname "$0")/../../.." # the repository root, where composer.json and testbench.yaml live

PHP_BIN="${PHP_BIN:-php}"
if ! command -v "$PHP_BIN" >/dev/null 2>&1 && [ -x "$HOME/Library/Application Support/Herd/bin/php" ]; then
    PHP_BIN="$HOME/Library/Application Support/Herd/bin/php"
fi
command -v "$PHP_BIN" >/dev/null 2>&1 || {
    printf 'php is not on PATH; set PHP_BIN\n' >&2
    exit 1
}

keep=0
[ "${1:-}" = "--keep" ] && keep=1

work="$(mktemp -d "${TMPDIR:-/tmp}/cabinet-e2e.XXXXXX")"
export CABINET_E2E_WORKDIR="$work"
export CABINET_E2E_DATABASE="$work/database.sqlite"
export CABINET_E2E_STORAGE="$work/storage"
export APP_ENV=testing
export APP_DEBUG=true
export CACHE_STORE=array
export QUEUE_CONNECTION=sync
export TESTBENCH_WORKING_PATH="$work"

server_pid=""

cleanup() {
    status=$?
    if [ -n "$server_pid" ] && kill -0 "$server_pid" 2>/dev/null; then
        kill "$server_pid" 2>/dev/null || true
        wait "$server_pid" 2>/dev/null || true
    fi
    if [ "$keep" = 1 ]; then
        printf '\n== work directory kept: %s\n' "$work"
    else
        rm -rf "$work"
    fi
    exit "$status"
}
trap cleanup EXIT INT TERM

fail() {
    printf '\n!! %s\n' "$1" >&2
    printf '   server log: %s\n' "$work/server.log" >&2
    exit 1
}

# The workbench app: the package's `testbench.yaml` with the fixture's provider. The database
# file and the storage root come from the environment, and the provider registers the two
# migrations of the fixture.
mkdir -p "$work/storage" "$work/bootstrap/cache"
touch "$CABINET_E2E_DATABASE" # sqlite does not make the file itself
ln -sfn "$PWD/vendor" "$work/vendor" # testbench resolves its vendor path from the working path
{
    printf 'laravel: %s\n' "$PWD/vendor/orchestra/testbench-core/laravel"
    printf '\nproviders:\n  - Cabinet\\CabinetServiceProvider\n  - Workbench\\App\\WorkbenchServiceProvider\n'
    printf '\nmigrations:\n  - %s\n  - %s\n' "$PWD/php/database/migrations" "$PWD/php/workbench/database/migrations"
} > "$work/testbench.yaml"

# A free port, so two runs (or another server) do not collide.
port="$("$PHP_BIN" -r '$s = stream_socket_server("tcp://127.0.0.1:0", $e, $m); echo parse_url(stream_socket_get_name($s, false), PHP_URL_PORT);')"

printf '== cabinet end-to-end\n'
printf '   work:   %s\n' "$work"
printf '   server: http://127.0.0.1:%s\n' "$port"

printf '\n== migrate a real SQLite database\n'
"$PHP_BIN" vendor/bin/testbench migrate --no-interaction >> "$work/server.log" 2>&1 \
    || fail 'the migration failed'

printf '\n== serve\n'
# `--no-reload` keeps the process environment: the run directory is passed through it.
"$PHP_BIN" vendor/bin/testbench serve --host 127.0.0.1 --port "$port" --no-reload >> "$work/server.log" 2>&1 &
server_pid=$!

for _ in $(seq 1 200); do
    if curl --fail --silent --max-time 1 "http://127.0.0.1:$port/_test/ping" >/dev/null 2>&1; then
        break
    fi
    if ! kill -0 "$server_pid" 2>/dev/null; then
        fail 'the server stopped before it answered'
    fi
    sleep 0.1
done
curl --fail --silent --max-time 2 "http://127.0.0.1:$port/_test/ping" >/dev/null 2>&1 \
    || fail "the server did not answer on http://127.0.0.1:$port"

printf '\n== scenario\n'
"$PHP_BIN" php/tests/e2e/scenario.php "http://127.0.0.1:$port" "$work" ${E2E_REPORT:+"$E2E_REPORT"} \
    || fail 'the scenario failed'

printf '\nAll end-to-end checks passed.\n'
