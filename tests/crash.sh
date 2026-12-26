#!/usr/bin/env bash
# Kills Raff 1,000 times, and Postgres every few seconds, while people use it and time flies. What
# Raff said is saved must still be there, and what it was doing has happened completely or not at
# all. Not part of every check: run it before a phase is reviewed.
#   tests/crash.sh [how many kills]
set -euo pipefail
set +m
cd "$(dirname "$0")/.."
source tests/set_up.sh
kills=${1:-1000} together=8
(cd server && cargo build --release --quiet)
raff=$PWD/server/target/release/raff
work=$(mktemp --directory --tmpdir="$PWD/server/target" crash.XXXX) # a real disk, not only memory
port=28479 # always the same one, also after a crash
postgres=$(docker run --detach --env POSTGRES_PASSWORD=test --publish "127.0.0.1:$port:5432" postgres:18 \
  -c max_connections=500)
trap exit INT TERM
trap 'touch "$work"/{stop,{0..7}.stop}; kill -KILL $(cat "$work"/*.pid) $(jobs -p) 2>/dev/null || true; docker rm --force --volumes "$postgres" >/dev/null; rm -r "$work"' EXIT
sql() { docker exec "$postgres" psql -qAt -U postgres "$@"; }
until docker exec "$postgres" pg_isready -q -h 127.0.0.1; do sleep 0.1; done

# A month passes: the cleaning at the next start deletes for real, and moves what is left.
time_flies="
  update versions set replaced_at = replaced_at - interval '31 days' where replaced_at is not null;
  update nodes set trashed_at = trashed_at - interval '31 days' where trashed_at > '-infinity';
  update stored_files set saved_at = saved_at - interval '31 days',
    removed_at = removed_at - interval '31 days' where saved_at is not null;"

one() { # <number>: kills one Raff again and again
  local name=crash$1 url=http://127.0.0.1:$((28480 + $1)) log=$work/$1.log cookie busy
  export RAFF__DATABASE__URL=postgres://postgres:test@127.0.0.1:$port/$name
  export RAFF__DATA=$work/$1 RAFF__HTTP__ADDRESS=${url#http://} RAFF__STORAGE__KEEP_FREE_MB=0
  sql -c "create database $name"
  # Like Docker: whenever it ends, it starts again.
  while [[ ! -e $work/$1.stop ]]; do
    "$raff" >>"$log" 2>&1 & echo $! >"$work/$1.pid"
    wait $! 2>/dev/null || true
  done &
  is_ready "$url"
  cookie=$(set_up "$url" "$(grep -oE '[0-9a-f]{5}-[0-9a-f]{5}' "$log" | tail -1)")
  add_shared "$url" "$cookie"
  bun tests/busy.ts "$url" "$cookie" 100000 >"$work/$1.result" 2>&1 & busy=$!
  for ((n = 0; n < kills / together; n++)); do
    # Sometimes in the middle of starting, sometimes after some work.
    sleep "0.$(printf %03d $((RANDOM % 600)))"
    ((n % 5)) || sql -d "$name" -c "$time_flies" 2>/dev/null || true # Postgres can be gone too
    kill -KILL "$(cat "$work/$1.pid")" 2>/dev/null && echo kill >>"$work/kills" || true
  done
  kill "$busy" 2>/dev/null || true # it ended already if something is lost
  wait "$busy" || true
  cat "$work/$1.result"
  touch "$work/$1.stop"
  kill "$(cat "$work/$1.pid")"
  while kill -0 "$(cat "$work/$1.pid")" 2>/dev/null; do sleep 0.05; done
}

look_at_the_disk() { # <number>
  local name=crash$1 log=$work/$1.log
  export RAFF__DATABASE__URL=postgres://postgres:test@127.0.0.1:$port/$name RAFF__DATA=$work/$1
  "$raff" check >"$work/$1.check" 2>>"$log" || { echo "BAD the disk of $name"; grep damaged "$log" | tail -5; return 1; }
  grep files/ "$work/$1.check" >>"$work/unknown" || true
  sql -d "$name" -c "select max(id) - count(*) from stored_files" >>"$work/gone"
}

crashes_of_postgres() {
  while sleep 4; [[ ! -e $work/stop ]]; do
    docker kill --signal KILL "$postgres" >/dev/null
    docker start "$postgres" >/dev/null
    echo crash >>"$work/postgres"
  done
}

start=$(date +%s)
crashes_of_postgres & crasher=$!
all=()
for ((number = 0; number < together; number++)); do one "$number" & all+=($!); done
wait "${all[@]}"
touch "$work/stop"; wait "$crasher" || true
seconds=$(($(date +%s) - start))
until docker exec "$postgres" pg_isready -q -h 127.0.0.1; do sleep 0.1; done
for ((number = 0; number < together; number++)); do look_at_the_disk "$number"; done
# Errors are fine while Postgres is gone. Anything else here would be new.
cat "$work"/*.log | sed -E 's/\x1b\[[0-9;]*m//g' | grep -oE '(ERROR|panicked).*' |
  sed -E 's/[0-9a-f-]{36}|[0-9]+/_/g' | cut -c1-200 | sort | uniq -c | sort -rn | head -12 || true
echo "killed Raff $(wc -l <"$work/kills") times and Postgres $(wc -l <"$work/postgres") times" \
  "in $seconds seconds, and $(paste -sd+ "$work/gone" | bc) files left the disk"
[[ ! -s $work/unknown ]] || { echo "BAD nobody knows these files"; head "$work/unknown"; exit 1; }
[[ $(cat "$work"/*.result | grep -c '^ok') == "$together" ]] || { echo "BAD something is lost"; exit 1; }
