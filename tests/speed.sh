#!/usr/bin/env bash
# How fast is a Raff that is full? Not part of every check, because a busy computer changes the
# numbers. Run it alone, before a phase is reviewed.
set -euo pipefail
source "$(dirname "$0")/stack.sh"
start_stack
RAFF_URL="http://localhost:$(compose port raff 8480 | cut -d: -f2)"
RAFF_CODE=$(setup_code)
export RAFF_URL RAFF_CODE
play() { (cd web && bunx playwright test "$@"); }
play --project setup >/dev/null

compose exec -T postgres psql -qU raff -v ON_ERROR_STOP=1 <<'SQL'
insert into people (name, email)
  select 'Person ' || n, 'person' || n || '@example.com' from generate_series(1, 10000) n;
insert into sessions (person_id, key_hash, kind, method, name, first_ip, last_ip, ends_at)
  select id, sha256(uuidv7()::text::bytea), 'web', 'password', 'Chrome on Linux', '10.0.0.1',
    '10.0.0.1', now() + interval '90 days'
  from people, generate_series(1, 5);
analyze;
SQL
echo "10,000 people with 5 devices each. 100 connections ask without a pause:"

cookie=$(bun -p "require('./web/test-results/sam.json').cookies.map((c) => c.name + '=' + c.value).join('; ')")
ask() { # <address> <slowest that is still fine, in ms, for 99 of 100>
  docker run --rm --network "${COMPOSE_PROJECT_NAME}_default" ghcr.io/hatoo/oha:1.17.0 \
    --no-tui --output-format json -c 100 -z 3s -w -H "Cookie: $cookie" "http://raff:8480$1" |
    bun -e '
      const [address, limit] = process.argv.slice(1);
      const { summary, latencyPercentiles: ms, statusCodeDistribution: codes } = await Bun.stdin.json();
      const [middle, slow] = [ms.p50, ms.p99].map((s) => (s * 1000).toFixed(1).padStart(6));
      const all = Object.keys(codes).join() === "200" && summary.successRate === 1;
      const good = all && slow < Number(limit);
      console.log(good ? "ok " : "BAD", address.padEnd(30),
        String(Math.round(summary.requestsPerSec)).padStart(6), "a second, half within", middle,
        "ms, 99 % within", slow, "ms", all ? "" : JSON.stringify(codes));
      process.exit(good ? 0 : 1);' "$1" "$2"
}
bad=0
ask /healthz 50 || bad=1
ask / 50 || bad=1
ask /api/start 100 || bad=1
ask /api/devices 100 || bad=1
ask /api/admin/people 500 || bad=1
ask "/api/admin/people?text=person77" 1000 || bad=1

bun tests/search.ts "$RAFF_URL" "$cookie" || bad=1
ask "/api/search?text=99.txt" 1000 || bad=1
ask "/api/search/inside?text=w1+w2+w3" 1000 || bad=1

bun tests/upload.ts "$RAFF_URL" "$cookie" || bad=1

play --project speed --no-deps --reporter line --output test-results/speed || bad=1
exit $bad
