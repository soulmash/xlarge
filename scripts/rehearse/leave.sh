#!/usr/bin/env bash
# Leave and the clock (spec 112): eight overlapping leave requests of one
# person at once, and eight clock-ins of one person at once, over two servers
# on one real database.
#
# The rules: two live requests of one person never overlap; one clock-in is
# open at most a person. The guard of both: the person's own row
# (`attendance_turn`), moved first in every request's and every clock line's
# transaction, so two at once meet on one key and the second goes again and
# reads what the first wrote.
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

# one <statement> : the one number a statement answers
one() {
  sql "$1" | python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list): found = found[-1]
print(found)'
}

build
start_database
workspace acme
xl admin entitlement grant --tenant acme --module attendance --note "for a rehearsal" >/dev/null 2>&1 || true
serve_many 18551
serve_many 18552
token=$(at 18551 "" auth.sign_in '{"email":"owner@example.com","password":"a long enough password"}' | head -1 | field token)
[ -n "$token" ] || fail "the owner could not sign in"
# Every day a working day, so any range counts.
at 18551 "$token" attendance.set_settings '{"workingDays":"1,2,3,4,5,6,7"}' >/dev/null

say "$ROUNDS rounds: eight overlapping requests at once, and eight clock-ins"
for round in $(seq 1 "$ROUNDS"); do
  ins_before=$(one "RETURN array::len(SELECT VALUE id FROM clock_line WHERE kind = 'in');")
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18551 + n % 2))
    # Eight different ranges, every one of them overlapping the others.
    (at "$port" "$token" attendance.ask_leave "{\"kind\":\"annual\",\"from\":\"203${round}-07-0$n\",\"to\":\"203${round}-07-20\"}" >"$WORK/ask-$n") &
    pids+=($!)
    (at "$port" "$token" attendance.clock_in '{}' >"$WORK/in-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  asked=0
  clocked=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/ask-$n")" in
      200) asked=$((asked + 1)) ;;
      400 | 409) grep -qE '"(attendance\.overlaps|db\.conflict)"' "$WORK/ask-$n" ||
        fail "round $round, request $n was refused with something else: $(head -1 "$WORK/ask-$n")" ;;
      *) fail "round $round, request $n was answered $(tail -1 "$WORK/ask-$n"): $(head -1 "$WORK/ask-$n")" ;;
    esac
    case "$(tail -1 "$WORK/in-$n")" in
      200) clocked=$((clocked + 1)) ;;
      400 | 409) grep -qE '"(attendance\.clocked_in_already|db\.conflict)"' "$WORK/in-$n" ||
        fail "round $round, clock-in $n was refused with something else: $(head -1 "$WORK/in-$n")" ;;
      *) fail "round $round, clock-in $n was answered $(tail -1 "$WORK/in-$n"): $(head -1 "$WORK/in-$n")" ;;
    esac
  done
  live=$(one "RETURN array::len(SELECT VALUE id FROM leave_request WHERE state = 'asked' AND string::starts_with(from_day, '203${round}'));")
  ins=$(( $(one "RETURN array::len(SELECT VALUE id FROM clock_line WHERE kind = 'in');") - ins_before ))
  [ "$asked" = 1 ] && [ "$live" = 1 ] && [ "$clocked" = 1 ] && [ "$ins" = 1 ] ||
    fail "round $round: $asked asked ($live kept), $clocked clocked in ($ins lines); not 1 and 1"
  # Out again, for the next round's clock-ins; the lines are kept.
  at 18551 "$token" attendance.clock_out '{}' >/dev/null
  printf '  round %s: one request kept, one clock-in open\n' "$round"
done

say "PASSED: no two requests overlap, and one clock-in is open at most"
