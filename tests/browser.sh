#!/usr/bin/env bash
# Uses every screen of a real Raff in a real browser.
set -euo pipefail
source "$(dirname "$0")/stack.sh"
start_stack
RAFF_URL="http://$(compose port raff 8480)"
export RAFF_URL
cd web && bunx playwright test "$@"
