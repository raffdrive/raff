#!/usr/bin/env bash
# Breaks every rule on purpose, in a copy, and makes sure the checks notice.
set -euo pipefail
export CARGO_TARGET_DIR=~/.cache/raff-rules # builds the libraries only once, and not in /tmp
mkdir -p "$CARGO_TARGET_DIR" && copy=$(mktemp -d "$CARGO_TARGET_DIR/copy-XXXX")
trap 'rm -rf "$copy"' EXIT
rsync -a --filter=':- .gitignore' --exclude=.git "$(dirname "$0")/../" "$copy"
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
printf '#[derive(ToSchema)]\nstruct Person;\n' >>server/api/src/lib.rs
stopped "Two things in the API with one name" "one would replace the other" "./check server"
echo '<select></select>' >>web/src/lib/ui/Row.svelte
stopped "A list that the browser draws" "Raff draws this itself" "./check web"
echo '<p class="starting:translate-y-2"></p>' >>web/src/lib/ui/Row.svelte
stopped "A move that Safari leaves out" "Safari leaves this out" "./check web"
sed -i '/"language": /d' web/messages/de.json
stopped "A text that one language does not have" "website de: language is missing" "bun tests/languages.ts"
echo 'pub  fn a( ){}' >>server/core/src/lib.rs
stopped "Untidy Rust" "Diff in" "cd server && cargo fmt --all --check"
echo '#[test] fn sum() { assert_eq!(1, 2); }' >>server/core/src/lib.rs
stopped "A failing test" "1 failed" "cd server && cargo nextest run"

sed -i 's/where name = \$1", name/where nam = $1", name/' server/db/src/settings.rs
stopped "A query that does not fit the tables" "cargo sqlx prepare" "cd server && SQLX_OFFLINE=true cargo check -q"
echo 'alter table people drop column name;' >server/db/migrations/9999_remove.sql
stopped "An update without a way back" 'removes something' "cd server && cargo nextest run no_step"
sed -i 's/where person_id = \$1$/where session_id = $1/' server/db/src/actions.rs
stopped "A query that reads a whole table" "is read completely by" "source tests/database.sh && cd server &&
  cargo sqlx prepare --workspace && cargo nextest run --ignore-default-filter every_query"

add api sqlx
stopped "SQL outside db/" "sqlx" "cd server && cargo deny check bans"
add core pdf_oxide
stopped "Reading files outside the helper" "pdf_oxide" "cd server && cargo deny check bans"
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
echo 'import Loader from "@lucide/svelte/icons/loader-circle"; export { Loader };' >web/src/size.ts
stopped "A loading circle" "import is restricted" "cd web && bun run lint"
echo 'const a = {b:1}' >web/src/size.ts
stopped "Untidy web code" "size.ts" "cd web && bun run format --check"

app=android/app/src/main/kotlin/app/raffdrive
echo 'val a = androidx.compose.material3.CircularProgressIndicatorDefaults' >$app/Circle.kt
stopped "A loading circle on the phone" "never a circle" "./check android"
echo 'fun a( ){}' >$app/Untidy.kt
stopped "Untidy Kotlin" "Untidy.kt" "cd android && ./gradlew -q style"
printf 'package app.raffdrive\n\nfun length(text: String) = text!!.length\n' >$app/Warning.kt
stopped "A warning in Kotlin" "warnings found" "cd android && ./gradlew -q compileDebugKotlin"
sed -i 's/guava:33[^=]*/guava:33.3.1-android/' android/app/gradle.lockfile
stopped "An app library with a known hole" "GHSA-xxph-c9ww-hj94" "./check libraries"

echo 'let a = ProgressView()' >ios/Raff/Circle.swift
stopped "A loading circle on the iPhone" "never a circle" "./check ios"

exit $missed
