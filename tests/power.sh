#!/usr/bin/env bash
# Pulls the plug again and again while people use Raff. On half of the computers something else
# also fills the whole disk every few seconds. What Raff said is saved must still be there. Not
# part of every check: run it before a phase is reviewed. It needs KVM.
#   tests/power.sh [how many power cuts]
set -Eeuo pipefail
trap 'echo "BAD line $LINENO: $BASH_COMMAND"' ERR
cd "$(dirname "$0")/.."
source tests/set_up.sh
cuts=${1:-40} together=4
docker build --quiet --tag raff-test . >/dev/null
docker build --quiet --tag raff-power tests/power >/dev/null
work=$(mktemp --directory)
trap exit INT TERM
trap 'docker rm --force --volumes raff-power-{0..3} >/dev/null 2>&1; rm -r "$work"' EXIT

one() { # <number>
  local computer=raff-power-$1 url=http://127.0.0.1:$((28490 + $1)) disk="" code cookie busy
  (($1 % 2)) && disk=full-disk
  docker run --detach --name "$computer" --device /dev/kvm --security-opt label=disable \
    --publish "${url#http://}:8480" raff-power /switch_on.sh "$disk" >/dev/null
  is_ready "$url"
  code=$(docker logs "$computer" 2>&1 | grep -oE '[0-9a-f]{5}-[0-9a-f]{5}' | tail -1)
  until cookie=$(set_up "$url" "$code"); do sleep 0.2; done # the disk can be full already
  until add_shared "$url" "$cookie"; do sleep 0.2; done
  bun tests/busy.ts "$url" "$cookie" 100000 >"$work/$1.result" 2>&1 & busy=$!
  for ((n = 0; n < cuts / together; n++)); do
    is_ready "$url" || break
    sleep "$((RANDOM % 4)).$((RANDOM % 1000))"
    docker kill --signal KILL "$computer" >/dev/null
    echo cut >>"$work/cuts"
    docker start "$computer" >/dev/null
  done
  is_ready "$url" || { echo "BAD it does not start again"; docker logs "$computer" 2>&1 | tail -3; }
  kill "$busy" 2>/dev/null || true # it ended already if something is lost
  wait "$busy" || true
  cat "$work/$1.result"
  docker logs "$computer" 2>&1 | grep -a 'the disk is full' >>"$work/full" || true
  docker logs "$computer" 2>&1 | grep -aE 'BAD|ERROR.*damaged|came after' | cut -c1-300 | tee -a "$work/damaged" | tail -5 || true
}

start=$(date +%s) all=()
for ((number = 0; number < together; number++)); do one "$number" & all+=($!); done
wait "${all[@]}"
echo "the disk was full $(wc -l <"$work/full") times, and we pulled the plug $(wc -l <"$work/cuts") times in $(($(date +%s) - start)) seconds"
[[ ! -s $work/damaged && $(cat "$work"/*.result | grep -c '^ok') == "$together" ]] || { echo "BAD something is lost or left over"; exit 1; }
