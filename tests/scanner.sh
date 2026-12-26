#!/usr/bin/env bash
# What does the real ClamAV say? The other tests only use a small imitation of it.
set -euo pipefail
source "$(dirname "$0")/stack.sh"
source tests/set_up.sh
export COMPOSE_PROFILES=clamav RAFF__SCANNER__CLAMAV=clamav:3310
start_stack
url=http://$(compose port raff 8480)
cookie=$(set_up "$url" "$(setup_code)")
ask() { curl -sf "$url$1" -H "Cookie: $cookie" -H "Origin: $url" "${@:2}"; }
folder=$(ask /api/drives | grep -oP '"folder":"\K[^"]+')

save() { # <name>, and what is in it comes from outside
  cat >"$work/file"
  ask "/api/folders/$folder/uploads" --data-binary "@$work/file" -H "Tus-Resumable: 1.0.0" \
    -H "Upload-Length: $(stat -c %s "$work/file")" -H "Upload-Metadata: path $(printf %s "$1" | base64)" \
    -H "Content-Type: application/offset+octet-stream"
}
work=$(mktemp --directory)
# Harmless, but every scanner has to find it. In two parts, so that none finds this script.
virus() { printf '%s%s' 'X5O!P%@AP[4\PZX54(P^)7CC)7}$EICAR' '-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*'; }
echo "a letter" | save letter
virus | save virus
virus | gzip | save virus.gz
head -c 110M /dev/urandom | save big
base64 --decode <<<UEsDBAoACQAAABlPml0C0YcbFQAAAAkAAAAGAAAAbGV0dGVyCIaQ+27UvXyCFOaITwmY9yZSU2qrUEsHCALRhxsVAAAACQAAAFBLAQIeAwoACQAAABlPml0C0YcbFQAAAAkAAAAGAAAAAAAAAAEAAACkgQAAAABsZXR0ZXJQSwUGAAAAAAEAAQA0AAAASQAAAAAA | save locked.zip

want="big: not_scannable, letter: clean, locked.zip: not_scannable, virus: infected, virus.gz: infected"
for _ in $(seq 100); do
  found=$(ask "/api/folders/$folder" |
    bun -p '(await Bun.stdin.json()).items.map((file) => `${file.name}: ${file.scan}`).join(", ")')
  [[ $found == "$want" ]] && break
  sleep 0.2
done
rm -r "$work"
[[ $found == "$want" ]] || { echo "BAD $found"; compose logs raff clamav --tail 40; exit 1; }
echo "ok  $found"
