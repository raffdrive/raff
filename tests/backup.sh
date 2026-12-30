#!/usr/bin/env bash
# The backup from docs/backup.md, with restic, while eight people work. Then everything is gone, comes
# back somewhere else, and is exactly what it was in the moment of the backup.
set -euo pipefail
source "$(dirname "$0")/stack.sh"
source tests/set_up.sh
mkdir -p server/target
work=$(mktemp --directory --tmpdir="$PWD/server/target" backup.XXXX)
trap 'kill $(jobs -p) 2>/dev/null || true; compose down --volumes --timeout 1 >/dev/null 2>&1; rm -r "$work"' EXIT
fail() { echo "BAD $1"; compose logs --tail 20; exit 1; }
restic() {
  docker run --rm --user "$RAFF_USER" --security-opt label=disable --volume "$work:$work" \
    --env RESTIC_PASSWORD=test --env RESTIC_CACHE_DIR="$work/cache" restic/restic:0.18.1 \
    --repo "$work/restic" --quiet "$@"
}

RAFF_DATA=$work/first RAFF_USER=$(id -u):$(id -g)
export RAFF_DATA RAFF_USER
mkdir "$RAFF_DATA"
start_stack
url=http://$(compose port raff 8480)
cookie=$(set_up "$url" "$(setup_code)")
add_shared "$url" "$cookie"
bun tests/busy.ts "$url" "$cookie" 1000 "$work/states" >"$work/result" & busy=$!
sleep "${1:-10}"
from=$(date +%s%3N)
compose exec -T postgres pg_dump -U raff -Fc raff >"$RAFF_DATA/database.dump"
to=$(date +%s%3N)
sleep 2 # a lot happens before the files are copied
restic init
restic backup "$RAFF_DATA" --exclude "$RAFF_DATA/cache"
kill "$busy"
wait "$busy" || true
cat "$work/result"
grep -q ^ok "$work/result" || fail "something is lost before the backup is even needed"
crashes=$(docker inspect --format '{{.State.OOMKilled}} {{.RestartCount}}' $(compose ps --quiet) | sort -u)
[[ $crashes == "false 0" ]] || fail "it ran out of memory or started again"

compose down --volumes --timeout 1 >/dev/null 2>&1
mkdir "$work/fast"
mv "$RAFF_DATA/cache" "$work/fast/"
rm -r "$RAFF_DATA"
restic restore latest --target "$work/other"
# The small pictures and the search are on another disk, and know things from after the backup.
RAFF_DATA=$work/other$RAFF_DATA RAFF_CACHE=$work/fast
export RAFF_CACHE
start_stack postgres
compose exec -T postgres pg_restore -U raff -d raff -1 <"$RAFF_DATA/database.dump"
start_stack
compose exec raff raff check >"$work/check" || { cat "$work/check"; fail "the disk"; }
url=http://$(compose port raff 8480)
echo "restored, and $(grep -c files/ "$work/check" || true) files on the disk are newer than the database"
bun tests/busy.ts compare "$url" "$cookie" "$work/states" "$from" "$to"
bun tests/busy.ts "$url" "$cookie" 3

mkdir "$work/export"
compose run --rm --volume "$work/export:/export" raff raff export /export
