#!/usr/bin/env bash
# Uses every screen of a real Raff in a real browser.
set -euo pipefail
source "$(dirname "$0")/stack.sh"
start_stack
RAFF_URL="http://$(compose port raff 8480)"
RAFF_CODE=$(setup_code)
export RAFF_URL RAFF_CODE
cd web && bunx playwright test "$@"
