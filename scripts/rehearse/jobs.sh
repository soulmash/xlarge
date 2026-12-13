#!/usr/bin/env bash
# Work orders (spec 110): eight jobs written at once over two servers on one
# real database.
#
# The rule: the numbers have no gap and no twin (IS-2026-0001, 0002, ...).
# The guard: the series' own row, which every job's transaction writes as it
# takes the next number, so two at once meet on one key and the second goes
# again after the first; the code's unique index is the backstop.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000

# serve_many <port> : one server for every workspace, each at its own name
serve_many() {
  "$BIN" --db "$DB" serve --domain d.test --port "$1" >"$WORK/serve-$1.log" 2>&1 &
  PIDS+=($!)
  wait_until_serving "$1" "$WORK/serve-$1.log"
}

# at <port> <token or ""> <action> <context> : body, then status
at() {
  curl -s -m 60 -w '\n%{http_code}' -X POST "http://127.0.0.1:$1/api/v1/action" \
    -H "host: acme.d.test" -H 'content-type: application/json' \
    ${2:+-H "authorization: Bearer $2"} \
    -d "{\"surfaceId\":\"\",\"action\":\"$3\",\"context\":$4}"
}

# numbers : the jobs' numbers, one a line, in order
numbers() {
  sql "SELECT VALUE code FROM work_order ORDER BY code;" |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list) and len(found) == 1 and isinstance(found[0], list): found = found[0]
print("\n".join(found))'
}

build
start_database
workspace acme
xl admin entitlement grant --tenant acme --module work_orders --note "for a rehearsal" >/dev/null 2>&1 || true
serve_many 18531
serve_many 18532
token=$(at 18531 "" auth.sign_in '{"email":"owner@example.com","password":"a long enough password"}' | head -1 | field token)
[ -n "$token" ] || fail "the owner could not sign in"

say "$ROUNDS rounds: eight jobs written at once"
for round in $(seq 1 "$ROUNDS"); do
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18531 + n % 2))
    (at "$port" "$token" work_orders.create "{\"title\":\"Round $round, job $n\",\"kind\":\"general\"}" >"$WORK/job-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  for n in 1 2 3 4 5 6 7 8; do
    [ "$(tail -1 "$WORK/job-$n")" = 200 ] ||
      fail "round $round, job $n was answered $(tail -1 "$WORK/job-$n"): $(head -1 "$WORK/job-$n")"
  done
  numbers >"$WORK/numbers"
  count=$(wc -l <"$WORK/numbers" | tr -d ' ')
  python3 - "$WORK/numbers" $((round * 8)) <<'EOF2' || fail "round $round: $(tr '\n' ' ' <"$WORK/numbers")"
import sys
numbers = [line.strip() for line in open(sys.argv[1]) if line.strip()]
want = int(sys.argv[2])
tails = sorted(int(code.rsplit("-", 1)[1]) for code in numbers)
assert tails == list(range(1, want + 1)), tails
EOF2
  printf '  round %s: %s jobs, numbered 1 to %s with no gap\n' "$round" "$count" "$count"
done

say "PASSED: one number a job, none skipped"
