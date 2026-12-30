#!/usr/bin/env bash
# Uses the app on every running emulator, with a real Raff. Never on a phone of somebody: it empties the app.
#   tests/phone.sh app.raffdrive.WholeAppTest   only this one
set -euo pipefail
source "$(dirname "$0")/stack.sh"
adb=${ANDROID_HOME:?the folder of the Android SDK}/platform-tools/adb
mapfile -t phones < <("$adb" devices | awk '/^emulator-.*\tdevice$/ { print $1 }')
((${#phones[@]})) || { echo "error: no emulator is running"; exit 1; }

start_stack
address=$(compose port raff 8480) port=${address##*:}
ask() { curl -sf -b "$admin" "http://$address/api/$1" -H "Origin: http://$address" --json "$2" "${@:3}"; }
admin=$(mktemp)
ask setup "{\"code\":\"$(setup_code)\",\"name\":\"Sam\",\"email\":\"sam@example.com\",\"password\":\"correct horse\"}" -c "$admin"
(cd android && ./gradlew --quiet assembleDebug assembleDebugAndroidTest)

# These log in and use the whole app. All others bring a server of their own, and want an app nobody uses.
whole=app.raffdrive.WholeAppTest,app.raffdrive.phone.FilesAppTest

try() { # <phone> <class or notClass> <which>
  local phone=("$adb" -s "$1") output version
  version="$1, Android $("${phone[@]}" shell getprop ro.build.version.release)"
  # Empty first: that also takes back what the app may do, and only putting it on again gives that.
  "${phone[@]}" shell pm clear app.raffdrive >/dev/null || true # it may be new there
  for apk in debug/app-debug androidTest/debug/app-debug-androidTest; do
    "${phone[@]}" install -r -g -t "android/app/build/outputs/apk/$apk.apk" >/dev/null
  done
  # Photos of a run that was stopped belong to nobody, so the test itself may not remove them.
  "${phone[@]}" shell "content delete --uri content://media/external/images/media --where \"_display_name like 'raff-test%'\""
  output=$("${phone[@]}" shell am instrument -w -e "$2" "$3" -e server "http://127.0.0.1:$port" \
    -e email "$1@example.com" -e password "'correct horse'" app.raffdrive.test/androidx.test.runner.AndroidJUnitRunner)
  # It ends well even when a test fails, so only its last words count.
  grep -q '^OK' <<<"$output" || { grep -vE '^\s+at (android|java|kotlin|androidx)' <<<"$output" | sed "s/^/$version: /"; return 1; }
  echo "ok  $version: $(grep -oP '^OK \(\K[^)]+' <<<"$output")"
}
all() { # <phone> [class]
  # Everybody has files of their own, so no phone moves the list of another. Only admins make shared drives.
  local link
  link=$(ask admin/people "{\"name\":\"Leo\",\"email\":\"$1@example.com\",\"isAdmin\":true}" | grep -oP '#\K[^"]+')
  ask invited "{\"key\":\"$link\",\"password\":\"correct horse\"}"
  "$adb" -s "$1" reverse "tcp:$port" "tcp:$port" >/dev/null
  if (($# > 1)); then try "$1" class "$2"; else try "$1" notClass "$whole" && try "$1" class "$whole"; fi
}
running=() failed=0
for phone in "${phones[@]}"; do all "$phone" "$@" & running+=($!); done
for one in "${running[@]}"; do wait "$one" || failed=1; done
exit $failed
