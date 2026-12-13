#!/usr/bin/env bash
# One lot with a hundred units, two servers, two hundred people trying to issue
# one unit each. A hundred get it, a hundred are told no, and the shelf never
# goes below zero.
#
# This is the rehearsal `stock` exists for. The in-memory tests prove the guard
# refuses a move that would go below zero; they cannot prove that two servers
# on one real database, racing over HTTP, do not both pass the check and both
# write. That is a property of how SurrealDB resolves two transactions writing
# one key, and `mem://` is not an oracle for it — measured at roughly one miss
# in fifty, which is why the rule is tested deterministically in Rust and the
# concurrency is rehearsed here instead.
#
# Over-refusal fails as loudly as under-refusal: a guard that refuses everything
# also never goes below zero.
source "$(dirname "$0")/common.sh"
# Two hundred issues from one address inside a minute, a hundred a server: past
# the door's general limit of a hundred a minute (spec 023), which this does not
# rehearse; `door-burst` does.
export XLARGE_RATE_PER_MINUTE=100000
ISSUES=${ISSUES:-200}
HELD=${HELD:-100}
# Busy loops for the length of the burst, at the rehearsal's own priority: the
# crowd meets a loaded machine on purpose, on any machine (spec 141). During
# `rehearse all` another project's build did it by chance, and 31 of 200 were
# answered `db.conflict`; eight loops at the lowest priority left the servers
# the machine and changed nothing (measured). LOAD at the machine's core
# count fills it.
LOAD=${LOAD:-0}

# A refusal is an HTTP failure whose body says why. The status separates the
# two kinds of answer; the *reason* is always read out of the body, because a
# 400 with the wrong code is a different defect from a 400.
refusal_code() { python3 -c 'import json,sys
try: print(json.load(sys.stdin).get("code",""))
except Exception: print("")'; }
must_work() {
  local what=$1 file=$2
  [ "$(tail -1 "$file")" = 200 ] ||
    fail "$what: $(head -1 "$file")"
}

build
start_database
workspace acme
serve acme 18201
serve acme 18202
TOKEN=$(sign_in 18201)
[ -n "$TOKEN" ] || fail "sign in"

say "a product kept in batches, and a lot holding $HELD"
call 18201 "$TOKEN" products.create \
  '{"sku":"ACID-1","name":"Sulphuric acid","unit":"KG"}' >"$WORK/product"
must_work products.create "$WORK/product"

# SUPPLIER and STOCK are among the six places a new workspace is given, so the
# rehearsal uses those rather than making its own. The line is this
# rehearsal's: a production place that does not issue to work, so what is
# measured is the negative guard alone and not the expiry rule beside it.
for place in LINE:production:Line; do
  IFS=: read -r code kind name <<<"$place"
  call 18201 "$TOKEN" stock.add_location \
    "{\"code\":\"$code\",\"name\":\"$name\",\"kind\":\"$kind\",\"issuesToWork\":false}" >"$WORK/place"
  must_work "stock.add_location $code" "$WORK/place"
done

# Lot-tracked, which is the case that matters: the previous system checked a
# lot-less issue against the product's whole total.
echo "UPDATE product SET stock_lot_tracked = true, version += 1;" |
  "$SURREAL" sql --endpoint "$DB" --user root --pass "$ROOT_PASS" --ns yerly --db t_acme \
    >/dev/null 2>&1 || fail "could not mark the product as lot-tracked"

call 18201 "$TOKEN" stock.find_or_create_lot \
  '{"sku":"ACID-1","code":"L-1"}' >"$WORK/lot"
must_work stock.find_or_create_lot "$WORK/lot"

call 18201 "$TOKEN" stock.receive \
  "{\"sku\":\"ACID-1\",\"lot\":\"L-1\",\"from\":\"SUPPLIER\",\"to\":\"STOCK\",\"qty\":\"$HELD\"}" \
  >"$WORK/receipt"
must_work stock.receive "$WORK/receipt"

beside=""
[ "$LOAD" -gt 0 ] && beside=", $LOAD busy loops beside them"
say "$ISSUES issues of one unit each, split between two servers$beside"
loads=()
for ((busy = 0; busy < LOAD; busy++)); do
  sh -c 'while :; do :; done' &
  # Stopped with everything else if the run dies part way.
  loads+=($!)
  PIDS+=($!)
done
jobs=()
for n in $(seq 1 "$ISSUES"); do
  port=$((18201 + n % 2))
  # Each answer on one line: the status, a tab, the body. Appended by one
  # `printf` so two finishing at once cannot interleave.
  (
    body=$(curl -s -m 30 -w '\n%{time_total} %{http_code}' -X POST "http://127.0.0.1:$port/api/v1/action" \
      -H 'content-type: application/json' -H "authorization: Bearer $TOKEN" \
      -d '{"surfaceId":"","action":"stock.issue","context":{"sku":"ACID-1","lot":"L-1","from":"STOCK","to":"LINE","qty":"1"}}')
    last=$(printf '%s' "$body" | tail -1)
    printf '%s\t%s\n' "${last##* }" "$(printf '%s' "$body" | head -1)" >>"$WORK/answers"
    printf '%s\n' "${last%% *}" >>"$WORK/seconds"
  ) &
  jobs+=($!)
done
for job in "${jobs[@]}"; do wait "$job"; done
# Spelled so, because an empty array is "unbound" to macOS's bash 3.2.
for load in ${loads[@]+"${loads[@]}"}; do kill "$load" 2>/dev/null; done
# How long a person waited for their answer, success or refusal.
python3 -c 'import sys
s = sorted(float(l) for l in open(sys.argv[1]) if l.strip())
at = lambda p: s[min(len(s) - 1, int(len(s) * p))]
print(f"answered in: p50 {at(0.5) * 1000:.0f} ms, p99 {at(0.99) * 1000:.0f} ms, slowest {s[-1] * 1000:.0f} ms")' "$WORK/seconds"

# Counted out of the bodies, never inferred from a status. An answered issue is
# the two ledger lines it wrote; a refusal is a code. Anything that is neither
# is counted separately and fails the run, because a refusal arriving with the
# wrong code is a different defect from one arriving at all.
answered=$(grep -c '^200\t' "$WORK/answers" || true)
refused=0
busy=0
other=0
while IFS=$'\t' read -r status body; do
  [ "$status" = 200 ] && continue
  code=$(printf '%s' "$body" | refusal_code)
  # The lot's own refusal: every issue names L-1, and a batch that is empty
  # says so by its own code, carrying the batch and the numbers — split from
  # the product-level one on 2026-09-18 so the sentence can name the batch.
  if [ "$code" = stock.lot_would_go_negative ]; then
    refused=$((refused + 1))
  # Busy, try again (spec 141): told only while the shelf still held enough,
  # since an issue that outlasts the crowd reads the shelf before it says so.
  elif [ "$status" = 503 ] && [ "$code" = db.busy ]; then
    busy=$((busy + 1))
  else
    other=$((other + 1))
    printf 'unexpected answer: %s %s\n' "$status" "$body" >>"$WORK/unexpected"
  fi
done <"$WORK/answers"
echo "answered 200: $answered of $ISSUES"
echo "refused: $refused"
echo "busy: $busy"
[ "$other" -eq 0 ] && echo "other: 0"
# Everything that was neither, first and in full: an answer nobody expected is
# the finding, and reporting the counts before it would bury it.
if [ "$other" -ne 0 ]; then
  echo "other: $other"
  sort "$WORK/unexpected" | uniq -c | sort -rn | head -5
  fail "$other answers were neither a success nor a shortage"
fi
[ "$answered" -le "$HELD" ] || fail "$answered issues succeeded; the lot held $HELD"
[ $((answered + refused + busy)) -eq "$ISSUES" ] || fail "$answered + $refused + $busy is not $ISSUES"
# Over-refusal fails as loudly as under-refusal: a lot not given out whole was
# held back by people told to try again, never by a shortage that was not one.
[ "$answered" -eq "$HELD" ] || [ "$busy" -gt 0 ] ||
  fail "$answered issues succeeded and nobody was told busy; the lot held $HELD"
[ "$refused" -le $((ISSUES - HELD)) ] || fail "$refused refusals, more than the $((ISSUES - HELD)) the lot could not cover"

say "the ledger sums to zero and was never below it"
# Through `sql`, which folds the newlines out. Written across three lines and
# piped straight to `surreal sql`, this was three statements and the reader fell
# back to "0" — so the assertion below passed for every possible answer, which
# `four-eyes.sh` is what found.
held=$(sql "SELECT <string>math::sum(qty) AS q FROM stock_move
            WHERE location.code = 'STOCK' GROUP ALL;" | one_number q)
echo "the warehouse holds: $held"
[ "$held" = "0" ] || fail "the warehouse holds $held after $HELD receipts and $HELD issues"

lines=$(sql "SELECT count() AS n FROM stock_move GROUP ALL;" | one_number n)
# Two lines a move: the receipt, and one for each issue that was allowed.
echo "ledger lines: $lines"
[ "$lines" -eq $(( (HELD + 1) * 2 )) ] 2>/dev/null ||
  fail "a refused issue left a line behind: $lines lines for $((HELD + 1)) moves"

say "the chain holds one entry per write and none per refusal"
chain=$(xl admin audit --tenant acme)
echo "$chain"
if grep -h "AUDIT NOT WRITTEN\|Specify a namespace" "$WORK"/serve-*.log; then fail "see above"; fi
# Four for the workspace and its owner, one for the sign-in above — the door
# has been in the chain since the phase-2 audit (ADR 0011) — then the four calls
# that set the shelf up: the product, the line, the lot and the receipt. The
# places a workspace is given are its starting data, written when it is made,
# not calls anybody placed. Every issue that was allowed adds one; every refusal
# adds none, which is the half of this that would pass unnoticed if the count
# were only asserted to be "whole".
setup=9
signed_in=$(sql "SELECT count() AS n FROM audit WHERE action = 'auth.signed_in' GROUP ALL;" |
  one_number n)
[ "$signed_in" = "1" ] ||
  fail "this rehearsal signs in once and the chain says it happened $signed_in time(s)"
[[ "$chain" == *"whole: $((setup + HELD)) entries"* ]] ||
  fail "expected $((setup + HELD)) entries: $setup for the set-up and one for each of $HELD allowed issues"
say "passed"
