#!/usr/bin/env bash
# One command, then a page opens. Also when Postgres goes away for a moment.
set -euo pipefail
cd "$(dirname "$0")/.."
export COMPOSE_PROJECT_NAME=raff-test-start
compose() { docker compose -f compose.yaml -f tests/compose.test.yaml "$@"; }
trap 'compose down --volumes --timeout 1 >/dev/null 2>&1' EXIT

fail() {
  echo "error: $1"
  compose logs --tail 30
  exit 1
}
status() { curl -s -o /dev/null -w '%{http_code}' --max-time 10 "http://$address$1"; }
until_status() { # <address> <status we wait for>
  for _ in $(seq 100); do
    [[ $(status "$1") == "$2" ]] && return
    sleep 0.1
  done
  fail "$1 never answered $2"
}

compose up --build --wait --quiet-pull
address=$(compose port raff 8480)
curl -s "http://$address/some/page" | grep -q '<!doctype html>' || fail "no page opens"
[[ $(status /api/nothing) == 404 ]] || fail "an unknown address of the API is not a 404"
echo "ok  one command, and a page opens"

compose kill postgres 2>/dev/null
until_status /readyz 503
[[ $(status /) == 200 ]] || fail "without Postgres not even the page opens"
compose start postgres 2>/dev/null
until_status /readyz 200
echo "ok  Postgres was killed, Raff stayed up and found it again"

started=$(date +%s%N)
compose kill raff 2>/dev/null
compose start raff 2>/dev/null
address=$(compose port raff 8480)
until_status /readyz 200
echo "ok  killed and ready again after $((($(date +%s%N) - started) / 1000000)) ms, Docker included"
