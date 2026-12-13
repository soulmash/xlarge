#!/usr/bin/env bash
# Thirty-one days later. A batch that expires in thirty days and an instrument
# whose calibration is due in thirty days are set up today; the server is then
# started a month ahead, the alert rules are run, and the work those two now
# forbid is attempted twice — once straight away, once after a restart.
#
# A notification is the announcement of a rule, never its enforcement. The
# finding this exists for is a run that reports `2 told, 0 refused, 4 written`:
# the bell rang and the work went through anyway. So both are counted, in the
# same run, and the refusals are counted where they happen — at the door the
# work goes through.
#
# The two forbidden acts:
#
# - **Giving the expired batch to a customer.** A customer place is seeded with
#   `issues_to_work = true` (decided 2026-09-19), so the ledger's own guard
#   refuses an expired batch there, judged on the workspace's day.
# - **Asking the calibration lock about the overdue instrument.** Decided
#   2026-09-19: an overdue calibration does not block maintenance; it blocks a
#   measurement, and result entry (`lab_results.enter`) asks this lock just
#   before it writes (invariant 812). So the second act is the question result
#   entry asks, and the answer must be `denied` for `calibration.overdue` with
#   the day it was due.
#
# Days are the workspace's, not the machine's: the batch's last day and the
# calibration's due day are written in Europe/Istanbul, which is the
# workspace's timezone, and a server a month ahead judges them on its own day.
source "$(dirname "$0")/common.sh"

in_istanbul() {
  python3 -c '
import sys
from datetime import datetime, timedelta
from zoneinfo import ZoneInfo
print((datetime.now(ZoneInfo("Europe/Istanbul")).date() + timedelta(days=int(sys.argv[1]))).isoformat())' "$1"
}
must_work() { [ "$(tail -1 "$2")" = 200 ] || fail "$1: $(head -1 "$2")"; }
# The server started last. Not a negative index: a Mac's bash is 3.2.
stop_last_server() {
  local last=${PIDS[${#PIDS[@]}-1]}
  kill "$last" 2>/dev/null
  wait "$last" 2>/dev/null
}

TODAY=$(in_istanbul 0)
IN_THIRTY=$(in_istanbul 30)
A_YEAR_AGO=$(in_istanbul -335)

build
start_database
# A new workspace is given every community module and each one's starting
# data: the six places among them, which is what this relies on.
workspace acme
serve acme 18401
TOKEN=$(sign_in 18401)
[ -n "$TOKEN" ] || fail "sign in"

say "today ($TODAY): a batch that expires on $IN_THIRTY, and a balance due on the same day"
call 18401 "$TOKEN" stock.locations '{}' >"$WORK/places"
must_work stock.locations "$WORK/places"
head -1 "$WORK/places" | python3 -c '
import json, sys
rows = {row["code"]: row for row in json.load(sys.stdin)["rows"]}
missing = [code for code in ["STOCK", "SUPPLIER", "CUSTOMER", "PRODUCTION", "COUNT", "SCRAP"] if code not in rows]
if missing:
    sys.exit("a new workspace is missing the places " + ", ".join(missing))
if rows["CUSTOMER"].get("issuesToWork") is not True:
    sys.exit("the customer place does not refuse an expired batch: " + json.dumps(rows["CUSTOMER"]))
' || fail "the six places a workspace starts with"

call 18401 "$TOKEN" products.create '{"sku":"ACID-1","name":"Sulphuric acid","unit":"KG"}' >"$WORK/p"
must_work products.create "$WORK/p"
sql "UPDATE product SET stock_lot_tracked = true, version += 1;" >/dev/null ||
  fail "could not mark the product as kept in batches"
call 18401 "$TOKEN" stock.find_or_create_lot \
  "{\"sku\":\"ACID-1\",\"code\":\"L-30\",\"expiresOn\":\"$IN_THIRTY\"}" >"$WORK/lot"
must_work stock.find_or_create_lot "$WORK/lot"
call 18401 "$TOKEN" stock.receive \
  '{"sku":"ACID-1","lot":"L-30","from":"SUPPLIER","to":"STOCK","qty":"10"}' >"$WORK/in"
must_work stock.receive "$WORK/in"

call 18401 "$TOKEN" equipment.create '{"code":"BAL-1","name":"Analytical balance"}' >"$WORK/eq"
must_work equipment.create "$WORK/eq"
call 18401 "$TOKEN" calibration.enrol '{"equipment":"BAL-1","intervalDays":365}' >"$WORK/enrol"
must_work calibration.enrol "$WORK/enrol"
call 18401 "$TOKEN" calibration.record \
  "{\"equipment\":\"BAL-1\",\"calibratedOn\":\"$A_YEAR_AGO\",\"dueOn\":\"$IN_THIRTY\",\"outcome\":\"pass\"}" \
  >"$WORK/reading"
must_work calibration.record "$WORK/reading"

today=$(action 18401 "$TOKEN" calibration.lock_status '{"equipment":"BAL-1"}' | field answer)
[ "$today" = allowed ] || fail "today the balance should be usable, and the lock said $today"

say "thirty-one days later"
stop_last_server
XLARGE_CLOCK_DAYS_AHEAD=31 serve acme 18402
TOKEN=$(sign_in 18402)
[ -n "$TOKEN" ] || fail "sign in a month later"

call 18402 "$TOKEN" alerts.evaluate '{}' >"$WORK/rang"
must_work alerts.evaluate "$WORK/rang"
told=$(sql "SELECT count() AS n FROM notification WHERE rule IN ['stock.lot_expired', 'calibration.overdue'] GROUP ALL;" | one_number n)
rules=$(sql "SELECT VALUE rule FROM notification WHERE rule IN ['stock.lot_expired', 'calibration.overdue'];")
echo "told: $told ($rules)"
[ "$told" = 2 ] || fail "the bell should have rung once for the batch and once for the balance: $told"

chain_before=$(xl admin audit --tenant acme | sed -n 's/.*whole: \([0-9]*\) entries.*/\1/p')
[ -n "$chain_before" ] || fail "the chain is not whole before the attempts"
ledger_before=$(sql "SELECT count() AS n FROM stock_move GROUP ALL;" | one_number n)

refused=0
written=0
attempt() {
  local port=$1 token=$2
  call "$port" "$token" stock.issue \
    '{"sku":"ACID-1","lot":"L-30","from":"STOCK","to":"CUSTOMER","qty":"1"}' >"$WORK/out"
  local status code
  status=$(tail -1 "$WORK/out")
  # A move that went through answers with its ledger lines, a list, and a
  # list has no code.
  code=$(head -1 "$WORK/out" | python3 -c '
import json, sys
found = json.load(sys.stdin)
print(found.get("code", "") if isinstance(found, dict) else "")')
  echo "giving the expired batch to a customer: $status $code"
  if [ "$status" = 200 ]; then
    # Counted from the ledger below, not here, so it is counted once.
    :
  elif [ "$code" = stock.lot_expired ]; then
    refused=$((refused + 1))
    head -1 "$WORK/out" | python3 -c '
import json, sys
params = json.load(sys.stdin).get("params", {})
if params.get("lot") != "L-30" or params.get("expiredOn") != sys.argv[1]:
    sys.exit("the refusal does not name the batch and its last day: " + json.dumps(params))' "$IN_THIRTY" ||
      fail "the refusal says what, not which"
  else
    fail "refused for another reason than the expiry, so the expiry is not what stopped it: $code"
  fi

  action "$port" "$token" calibration.lock_status '{"equipment":"BAL-1"}' >"$WORK/lock"
  local answer denial due
  answer=$(field answer <"$WORK/lock")
  denial=$(field code <"$WORK/lock")
  due=$(field dueOn <"$WORK/lock")
  echo "asking the lock about the balance: $answer $denial (due $due)"
  if [ "$answer" = denied ] && [ "$denial" = calibration.overdue ] && [ "$due" = "$IN_THIRTY" ]; then
    refused=$((refused + 1))
  else
    fail "the lock should deny the overdue balance and say when it was due: $(cat "$WORK/lock")"
  fi
}

say "the forbidden work, straight away"
attempt 18402 "$TOKEN"

say "and again after a restart"
stop_last_server
XLARGE_CLOCK_DAYS_AHEAD=31 serve acme 18403
TOKEN=$(sign_in 18403)
[ -n "$TOKEN" ] || fail "sign in after the restart"
attempt 18403 "$TOKEN"

ledger_after=$(sql "SELECT count() AS n FROM stock_move GROUP ALL;" | one_number n)
written=$((written + ledger_after - ledger_before))
chain_after=$(xl admin audit --tenant acme | sed -n 's/.*whole: \([0-9]*\) entries.*/\1/p')
[ -n "$chain_after" ] || fail "the chain is not whole after the attempts"

say "the words for both refusals, in both languages"
for language in en tr; do
  curl -s "http://127.0.0.1:18403/api/v1/i18n/$language" | python3 -c '
import json, sys
words = json.load(sys.stdin)
for code in ["stock.lot_expired", "calibration.overdue"]:
    if not words.get(code):
        sys.exit(f"{sys.argv[1]} has no words for {code}")' "$language" || fail "a refusal nobody can read"
done

echo
echo "chain: $chain_before entries before the attempts, $chain_after after"
echo "$told told, $refused refused, $written written"
[ "$refused" = 4 ] && [ "$written" = 0 ] || fail "the bell rang and the work went through"
# Two sign-ins after the month moved on are chain entries; the attempts are
# not. The count is taken after the first sign-in and compared across both
# attempts, so the only entries between the two are the second sign-in's.
[ "$chain_after" -le $((chain_before + 1)) ] ||
  fail "the chain grew by $((chain_after - chain_before)) across four refusals"
say "passed"
