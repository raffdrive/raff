#!/usr/bin/env bash
# Uses every screen of a real Raff in a real browser, together with a real SSO.
set -euo pipefail
source "$(dirname "$0")/stack.sh"
start_stack
# Passkeys need a name, not an IP.
RAFF_URL="http://localhost:$(compose port raff 8480 | cut -d: -f2)"
RAFF_LINKS=$(compose port raff 8481)
RAFF_CODE=$(setup_code)
export RAFF_URL RAFF_LINKS RAFF_CODE
start_stack dex
RAFF_SSO=$(compose port dex 5556)
export RAFF_SSO
cd web && bunx playwright test --project alone "$@"
