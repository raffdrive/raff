# Used by the other tests: a whole Raff in containers, on a free port, gone afterwards.
cd "$(dirname "${BASH_SOURCE[0]}")/.."
export COMPOSE_PROJECT_NAME="raff-test-$(basename "$0" .sh)"
stack=$PWD
compose() { docker compose -f "$stack/compose.yaml" -f "$stack/tests/compose.test.yaml" "$@"; }
clean() { compose --profile "*" down --volumes --timeout 1 >/dev/null 2>&1; }
trap clean EXIT
clean # one that was stopped halfway can still be there, with an old setup

start_stack() { # [more parts]
  local log
  log=$(compose up --build --wait "$@" 2>&1) || { echo "$log"; exit 1; }
}
setup_code() { compose logs raff | grep -oE '[0-9a-f]{5}-[0-9a-f]{5}'; }
