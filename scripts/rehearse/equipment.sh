#!/usr/bin/env bash
# Every rule of equipment that spans several records, raced by eight writers at
# once over two servers on one real database (spec 034; ADR 0014, the
# write-skew rule of 2026-10-06).
#
# Four races, each with the guard that keeps it named:
#
# - eight bookings of one instrument for overlapping times: one lands, seven are
#   told it is taken. Guard: every booking writes the instrument's key row.
# - seven bookings beside the fault that stops their instrument: every booking
#   that lands was written before the fault, and the rest are told it is out of
#   service. Guard: the same key row, which a stopping fault writes too.
# - eight meter readings of one instrument: in the order they were stamped,
#   none is lower than one before it. Guard: the same key row.
# - eight due-date runs at once over a plan due by its day and by its meter:
#   one open request. Guard: a unique index only open work carries.
#
# The in-memory tests race these forty times each (`equipment/tests`); they
# cannot prove that two servers on one surrealkv store resolve two transactions
# writing one key the same way, which is a property of the store. Over-refusal
# fails as loudly as under-refusal: a guard that refuses everything also never
# double-books.
# On a store on disk unless told otherwise: what is proved is the store's.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
WRITERS=${WRITERS:-8}

refusal_code() { python3 -c 'import json,sys
try: print(json.load(sys.stdin).get("code",""))
except Exception: print("")'; }
must_work() {
  local what=$1 file=$2
  [ "$(tail -1 "$file")" = 200 ] || fail "$what: $(head -1 "$file")"
}
# A day and a time, n days from now, in UTC with its offset written.
at() { python3 -c "import datetime,sys
d = datetime.datetime.now(datetime.timezone.utc).date() + datetime.timedelta(days=int(sys.argv[1]))
print(f'{d}T{sys.argv[2]}:00Z')" "$1" "$2"; }
day() { python3 -c "import datetime,sys
print(datetime.datetime.now(datetime.timezone.utc).date() + datetime.timedelta(days=int(sys.argv[1])))" "$1"; }

# race <file> <context json>... : each context posted at once, alternating
# between the two servers; every answer on its own line, status, tab, body.
race() {
  local out=$1 action=$2
  shift 2
  : >"$out"
  local n=0 pids=()
  for context in "$@"; do
    n=$((n + 1))
    port=$((18401 + n % 2))
    (
      body=$(curl -s -m 30 -w '\n%{http_code}' -X POST "http://127.0.0.1:$port/api/v1/action" \
        -H 'content-type: application/json' -H "authorization: Bearer $TOKEN" \
        -d "{\"surfaceId\":\"\",\"action\":\"$action\",\"context\":$context}")
      printf '%s\t%s\n' "$(printf '%s' "$body" | tail -1)" "$(printf '%s' "$body" | head -1 | tr -d '\t')" >>"$out"
    ) &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
}

# tally <file> <allowed refusal code> : prints "landed refused", fails on any
# other answer — a refusal with the wrong code is a different defect.
tally() {
  local file=$1 allowed=$2 landed=0 refused=0
  while IFS=$'\t' read -r status body; do
    if [ "$status" = 200 ]; then
      landed=$((landed + 1))
    elif [ "$(printf '%s' "$body" | refusal_code)" = "$allowed" ]; then
      refused=$((refused + 1))
    else
      fail "an answer that was neither a write nor $allowed: $status $body"
    fi
  done <"$file"
  echo "$landed $refused"
}

build
start_database
workspace acme
serve acme 18401
serve acme 18402
TOKEN=$(sign_in 18401)
[ -n "$TOKEN" ] || fail "sign in"

say "four instruments, two of them with a meter"
for spec in "HPLC-1:" "GC-1:" "PUMP-1:hours" "OVEN-1:hours"; do
  IFS=: read -r code unit <<<"$spec"
  meter=""
  [ -n "$unit" ] && meter=",\"meterUnit\":\"$unit\""
  call 18401 "$TOKEN" equipment.create "{\"code\":\"$code\",\"name\":\"$code\"$meter}" >"$WORK/made"
  must_work "equipment.create $code" "$WORK/made"
  eval "ID_${code%%-*}=$(head -1 "$WORK/made" | field id)"
done

say "race 1 of 4: $WRITERS bookings of HPLC-1 for overlapping times"
contexts=()
for n in $(seq 1 "$WRITERS"); do
  # Each starts a quarter of an hour after the one before and runs two hours:
  # every one overlaps every other.
  minutes=$(printf '%02d' $(((n - 1) * 5)))
  contexts+=("{\"id\":\"$ID_HPLC\",\"startsAt\":\"$(at 2 "10:$minutes")\",\"endsAt\":\"$(at 2 "12:$minutes")\",\"purpose\":\"race $n\"}")
done
race "$WORK/bookings" equipment.book "${contexts[@]}"
read -r landed refused < <(tally "$WORK/bookings" equipment.booking_overlaps)
echo "landed: $landed, told it is taken: $refused"
[ "$landed" -eq 1 ] || fail "$landed overlapping bookings landed; exactly one may"
[ "$refused" -eq $((WRITERS - 1)) ] || fail "$refused refusals, expected $((WRITERS - 1))"
live=$(sql "SELECT count() AS n FROM equipment_booking WHERE state = 'booked' AND equipment = equipment:$ID_HPLC GROUP ALL;" | one_number n)
[ "$live" = 1 ] || fail "the database holds $live live bookings of HPLC-1"

say "race 2 of 4: $((WRITERS - 1)) bookings of GC-1 beside the fault that stops it"
contexts=()
for n in $(seq 1 $((WRITERS - 1))); do
  # Apart from each other: only the fault can refuse them.
  hour=$(printf '%02d' $((7 + n)))
  contexts+=("{\"id\":\"$ID_GC\",\"startsAt\":\"$(at 3 "$hour:00")\",\"endsAt\":\"$(at 3 "$hour:30")\",\"purpose\":\"race $n\"}")
done
: >"$WORK/stopped"
(
  body=$(curl -s -m 30 -w '\n%{http_code}' -X POST "http://127.0.0.1:18402/api/v1/action" \
    -H 'content-type: application/json' -H "authorization: Bearer $TOKEN" \
    -d '{"surfaceId":"","action":"equipment.report_fault","context":{"title":"Seized","equipment":"GC-1","stopsUse":true}}')
  printf '%s\n' "$body" >"$WORK/stopped"
) &
fault_pid=$!
race "$WORK/beside" equipment.book "${contexts[@]}"
wait "$fault_pid"
[ "$(tail -1 "$WORK/stopped")" = 200 ] || fail "the fault was not reported: $(head -1 "$WORK/stopped")"
read -r landed refused < <(tally "$WORK/beside" equipment.out_of_service)
echo "landed before the fault: $landed, told it is out of service: $refused"
[ $((landed + refused)) -eq $((WRITERS - 1)) ] || fail "an answer went missing"
# A booking that landed committed before the fault began, or it would have met
# the fault on the key and run again; so it was written first.
late=$(sql "LET \$f = (SELECT VALUE created_at FROM equipment_fault WHERE equipment = equipment:$ID_GC)[0];
            SELECT count() AS n FROM equipment_booking WHERE equipment = equipment:$ID_GC AND created_at > \$f GROUP ALL;" |
  python3 -c 'import json,sys
found = json.load(sys.stdin)
rows = found[-1] if isinstance(found, list) else []
print(rows[0]["n"] if rows else 0)')
[ "$late" = 0 ] || fail "$late booking(s) landed after the fault that stopped the instrument"
call 18401 "$TOKEN" equipment.book \
  "{\"id\":\"$ID_GC\",\"startsAt\":\"$(at 4 10:00)\",\"endsAt\":\"$(at 4 11:00)\",\"purpose\":\"after\"}" >"$WORK/after"
[ "$(head -1 "$WORK/after" | refusal_code)" = equipment.out_of_service ] ||
  fail "a booking after the fault was not refused: $(head -1 "$WORK/after")"

say "race 3 of 4: $WRITERS meter readings of PUMP-1 at once"
contexts=()
for n in $(seq 1 "$WRITERS"); do
  # In no particular order: whichever lands, none may land below one before it.
  value=$(((n * 37) % WRITERS + 100))
  contexts+=("{\"id\":\"$ID_PUMP\",\"value\":\"$value\"}")
done
race "$WORK/readings" equipment.record_reading "${contexts[@]}"
read -r landed refused < <(tally "$WORK/readings" equipment.reading_below_last)
echo "counted: $landed, told it is below the last: $refused"
[ "$landed" -ge 1 ] || fail "no reading landed"
order=$(sql "SELECT VALUE <string>value FROM equipment_reading WHERE equipment = equipment:$ID_PUMP ORDER BY read_at;" |
  python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list) and found and isinstance(found[0], list): found = found[0]
print(" ".join(found))')
echo "in the order they were stamped: $order"
python3 -c 'import sys
values = [float(v) for v in sys.argv[1].split()]
sys.exit(0 if values == sorted(values) else 1)' "$order" || fail "a reading landed below one stamped before it: $order"
[ "$(echo "$order" | wc -w | tr -d ' ')" -eq "$landed" ] || fail "the readings kept are not the ones answered"

say "race 4 of 4: $WRITERS due-date runs over a plan due by its day and its meter"
call 18401 "$TOKEN" equipment.record_reading "{\"id\":\"$ID_OVEN\",\"value\":\"100\"}" >"$WORK/r"
must_work "the oven's first reading" "$WORK/r"
call 18401 "$TOKEN" equipment.create_plan \
  "{\"equipment\":\"OVEN-1\",\"title\":\"Service\",\"intervalDays\":\"30\",\"nextDueOn\":\"$(day -1)\",\"intervalMeter\":\"50\"}" >"$WORK/plan"
must_work equipment.create_plan "$WORK/plan"
call 18401 "$TOKEN" equipment.record_reading "{\"id\":\"$ID_OVEN\",\"value\":\"200\"}" >"$WORK/r"
must_work "the oven's reading past its mark" "$WORK/r"
contexts=()
for _ in $(seq 1 "$WRITERS"); do contexts+=('{}'); done
race "$WORK/runs" equipment.raise_due_requests "${contexts[@]}"
read -r landed refused < <(tally "$WORK/runs" none)
echo "runs answered: $landed"
open=$(sql "SELECT count() AS n FROM maintenance_request WHERE plan != NONE AND state IN ['new', 'in_progress'] GROUP ALL;" | one_number n)
echo "open requests for the plan: $open"
[ "$open" = 1 ] || fail "the plan has $open open requests; at most one, and here exactly one"

say "the chain is whole"
chain=$(xl admin audit --tenant acme)
echo "$chain"
[[ "$chain" == *"whole: "* ]] || fail "the chain is not whole"
if grep -h "AUDIT NOT WRITTEN\|panicked" "$WORK"/serve-*.log; then fail "see above"; fi
say "passed"
