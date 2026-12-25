#!/usr/bin/env bash
# Breaks every rule on purpose, in a copy, and makes sure the checks notice.
set -euo pipefail
copy=$(mktemp -d)
trap 'rm -rf "$copy"' EXIT
git -C "$(dirname "$0")/.." ls-files -co --exclude-standard -z | (cd "$(dirname "$0")/.." && xargs -0 cp --parents -t "$copy")
cd "$copy"
git init -q && git add -A && git -c commit.gpgsign=false -c user.name=t -c user.email=t@t commit -qm start
(cd web && bun install --frozen-lockfile >/dev/null 2>&1)
missed=0

# stopped <the rule> <part of the message we expect> <the check>
# The change itself was made just before. It is undone afterwards.
stopped() {
  local output
  if output=$(bash -c "$3" 2>&1); then
    echo "MISSED   $1: the check was happy"
    missed=1
  elif ! grep -qF -- "$2" <<<"$output"; then
    echo "MISSED   $1: stopped, but for another reason:"
    tail -5 <<<"$output"
    missed=1
  else
    echo "stopped  $1"
  fi
  git reset -q --hard && git clean -qfd
}
add() { (cd "server/$1" && cargo add -q "$2" 2>/dev/null); }

echo 'pub fn first(v: &[u8]) -> u8 { *v.first().unwrap() }' >>server/core/src/lib.rs
stopped "Code that can stop the program" "clippy::unwrap-used" "cd server && cargo clippy -q -- -D warnings"
echo 'pub fn first(v: &[u8]) -> u8 { unsafe { *v.as_ptr() } }' >>server/core/src/lib.rs
stopped "Unsafe code" "unsafe-code" "cd server && cargo clippy -q -- -D warnings"
sed -i '/^\[lints\]/,$d' server/core/Cargo.toml
stopped "A part that skips the shared rules" "does not take over" "./check server"
echo 'pub  fn a( ){}' >>server/core/src/lib.rs
stopped "Untidy Rust" "Diff in" "cd server && cargo fmt --all --check"
echo '#[test] fn sum() { assert_eq!(1, 2); }' >>server/core/src/lib.rs
stopped "A failing test" "1 failed" "cd server && cargo nextest run"

add api sqlx
stopped "SQL outside db/" "sqlx" "cd server && cargo deny check bans"
add core libvips
stopped "Reading files outside the helper" "libvips" "cd server && cargo deny check bans"
add core time@=0.1.43
stopped "A Rust library with a known hole" "RUSTSEC-2020-0071" "cd server && cargo deny check advisories"
add core mp3lame-sys
stopped "A Rust library with a licence we cannot use" "LGPL-3.0" "cd server && cargo deny check licenses"
add core itoa
stopped "A library nobody explained" "itoa: not in LIBRARIES.md" "bun tests/libraries.ts"

(cd web && bun add lodash@4.17.15 >/dev/null 2>&1)
stopped "A web library with a known hole" "lodash" "cd web && bun audit"
echo 'const size: number = "big";' >web/src/size.ts
stopped "A wrong type" "not assignable" "cd web && bun run types"
echo 'debugger;' >web/src/size.ts
stopped "A common web mistake" "debugger" "cd web && bun run lint"
echo 'const a = {b:1}' >web/src/size.ts
stopped "Untidy web code" "size.ts" "cd web && bun run format --check"

exit $missed
