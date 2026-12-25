#!/usr/bin/env bash
# Uses every screen of a real Raff in a real browser.
set -euo pipefail
source "$(dirname "$0")/stack.sh"
start_stack
# Passkeys need a name, not an IP.
RAFF_URL="http://localhost:$(compose port raff 8480 | cut -d: -f2)"
RAFF_CODE=$(setup_code)
export RAFF_URL RAFF_CODE
cd web && bunx playwright test "$@"
