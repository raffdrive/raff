#!/usr/bin/env bash
# One command, then a page opens. Also when Postgres goes away for a moment.
set -euo pipefail
source "$(dirname "$0")/stack.sh"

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

start_stack
address=$(compose port raff 8480)
curl -s "http://$address/some/page" | grep -q '<!doctype html>' || fail "no page opens"
[[ $(status /api/nothing) == 404 ]] || fail "an unknown address of the API is not a 404"
echo "ok  one command, and a page opens"

code=$(setup_code) || fail "no code in the log"
cookies=$(mktemp)
logged_in() { curl -s -b "$cookies" "http://$address/api/start" | grep -q '"name":"Sam"'; }
curl -sf -c "$cookies" "http://$address/api/setup" -H "Origin: http://$address" --json \
  "{\"code\":\"$code\",\"name\":\"Sam\",\"email\":\"sam@example.com\",\"password\":\"correct horse\"}" ||
  fail "the code from the log does not work"
logged_in || fail "not logged in after the setup"
echo "ok  set up with the code from the log"

[[ $(compose exec raff raff link SAM@example.com) =~ /invited#.{43}$ ]] || fail "no link for a lost admin"
[[ $(compose exec raff raff link leo@example.com 2>&1) == *"Nobody can log in"* ]] || fail "a link for nobody"
echo "ok  a new link for an admin who lost their password"

half=$(compose run --rm -e RAFF__SSO__ADDRESS=https://sso.example.com raff 2>&1 || true)
[[ $half == *"needs RAFF__SSO__ADDRESS and"* ]] || fail "half an SSO in the settings, and nobody says so: $half"
echo "ok  settings from environment variables, and it says what is missing"

links=$(compose port raff 8481)
[[ $(curl -s -o /dev/null -w '%{http_code}' "http://$links/s") == 200 ]] || fail "no page for public links"
[[ $(curl -s -w '%{http_code}' -b "$cookies" "http://$links/api/start") == 404 ]] ||
  fail "the port for public links has more than that"
echo "ok  a second port with public links and nothing else"

# A PDF, photos, an old Excel file, a letter and slides. All have a picture, except the locked ones.
files=$(find server/helper/tests/files -type f | wc -l)
compose run --rm --volume "$PWD/server/helper/tests/files:/import:ro" raff \
  raff import /import sam@example.com 2>&1 | grep -q "$files new files" || fail "the import does not work"
get() { curl -sf -b "$cookies" "http://$address$1"; }
for _ in $(seq 100); do
  inside=$(get "/api/search/inside?text=lighthouse")
  [[ $inside == *'"unread":0'* ]] && break
  sleep 0.1
done
[[ $inside == *letter.pdf* ]] || fail "the words in a PDF are not found: $inside"
folder=$(get /api/start | grep -oP '"folder":"\K[^"]+' | head -1)
open=$(find server/helper/tests/files -maxdepth 1 -type f | wc -l) # the locked ones are in a folder
[[ $(get "/api/folders/$folder" | grep -o '"hasSmall":true' | wc -l) == "$open" ]] || fail "no pictures"
echo "ok  files from a folder, the words in them, and small pictures"

compose kill postgres 2>/dev/null
until_status /readyz 503
[[ $(status /) == 200 ]] || fail "without Postgres not even the page opens"
compose start postgres 2>/dev/null
until_status /readyz 200
echo "ok  Postgres was killed, Raff stayed up and found it again"

started=$(date +%s%N)
compose kill raff 2>/dev/null
compose wait raff >/dev/null 2>&1 || true # Docker does not start what it believes is still running
compose start raff 2>/dev/null
address=$(compose port raff 8480)
until_status /readyz 200
logged_in || fail "Sam was logged out by a restart"
[[ $(compose logs raff | grep -c "Raff is not set up yet") == 1 ]] || fail "asks for a setup again"
echo "ok  killed and ready again after $((($(date +%s%N) - started) / 1000000)) ms, Docker included"
