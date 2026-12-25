# Used by the other tests: a whole Raff in containers, on a free port, gone afterwards.
cd "$(dirname "${BASH_SOURCE[0]}")/.."
export COMPOSE_PROJECT_NAME="raff-test-$(basename "$0" .sh)"
compose() { docker compose -f compose.yaml -f tests/compose.test.yaml "$@"; }
trap 'compose down --volumes --timeout 1 >/dev/null 2>&1' EXIT

start_stack() { # [more parts]
  local log
  log=$(compose up --build --wait "$@" 2>&1) || { echo "$log"; exit 1; }
}
setup_code() { compose logs raff | grep -oE '[0-9a-f]{5}-[0-9a-f]{5}'; }
