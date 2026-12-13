#!/usr/bin/env bash
# Timesheets (spec 089): eight lines of four hours at once for one person and
# one day, over two servers on one real database.
#
# The rule: one person's hours on one day never pass 24. The guard: every
# line moves that person's day row in its own transaction, so two lines
# written at once both write one row and the second is retried after the
# first, reading what the first left; the row's own assertion is the
# backstop.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000

build
start_database
workspace acme
serve acme 18311
serve acme 18312
TOKEN=$(sign_in 18311)
[ -n "$TOKEN" ] || fail "sign in"

field_of() { head -1 | python3 -c "import json,sys; print(json.load(sys.stdin).get('$1', ''))"; }

project=$(call 18311 "$TOKEN" project.create '{"name":"Website"}' | field_of id)
[ -n "$project" ] || fail "no project"
task=$(call 18311 "$TOKEN" project.add_task "{\"id\":\"$project\",\"name\":\"Home page\"}" | field_of id)
[ -n "$task" ] || fail "no task"

on_the_day() {
  sql "RETURN <decimal> math::sum(SELECT VALUE hours FROM project_hours WHERE day = '$1');" |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list): found = found[-1]
print(found)'
}

say "$ROUNDS rounds: eight lines of 4 h at once, one person, one day each"
for round in $(seq 1 "$ROUNDS"); do
  day="2026-10-$(printf '%02d' $((10 + round)))"
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18311 + n % 2))
    (call "$port" "$TOKEN" project.log_hours \
      "{\"task\":\"$task\",\"hours\":\"4\",\"day\":\"$day\"}" >"$WORK/log-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  written=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/log-$n")" in
      200) written=$((written + 1)) ;;
      400 | 409) grep -q '"project\.day_full"' "$WORK/log-$n" ||
        fail "round $round, line $n was refused with something other than a full day: $(head -1 "$WORK/log-$n")" ;;
      *) fail "round $round, line $n was answered $(tail -1 "$WORK/log-$n"): $(head -1 "$WORK/log-$n")" ;;
    esac
  done
  total=$(on_the_day "$day")
  [ "$written" = 6 ] && [ "$total" = 24 ] ||
    fail "round $round: $written lines written and $total hours on the day, not 6 and 24"
  printf '  round %s: 6 lines written, 2 refused, 24 hours on the day\n' "$round"
done

say "PASSED: one person's day never passed 24 hours"
