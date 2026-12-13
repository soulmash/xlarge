#!/usr/bin/env bash
# Teams and events (spec 111): eight puts of one person on one team at once,
# and eight answers of one person to one event at once, over two servers on
# one real database.
#
# The rules: a person is on a team once; a person answers an event once, a
# second answer changing the first. The guards: the team's own row, which
# every put writes after asking whether the person is on it, so two at once
# meet on one key and the second goes again and is refused; and the answer's
# own row, keyed by the event and the person, which eight write as one.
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
for module in teams company_events; do
  xl admin entitlement grant --tenant acme --module "$module" --note "for a rehearsal" >/dev/null 2>&1 || true
done
serve_many 18541
serve_many 18542
token=$(at 18541 "" auth.sign_in '{"email":"owner@example.com","password":"a long enough password"}' | head -1 | field token)
[ -n "$token" ] || fail "the owner could not sign in"

say "$ROUNDS rounds: eight puts of one person on one team, eight answers to one event"
for round in $(seq 1 "$ROUNDS"); do
  team=$(at 18541 "$token" teams.create "{\"name\":\"Round $round\"}" | head -1 | field id)
  [ -n "$team" ] || fail "round $round: no team"
  event=$(at 18541 "$token" company_events.create "{\"title\":\"Round $round\",\"startsAt\":\"2030-11-0${round}T09:00\"}" | head -1 | field id)
  [ -n "$event" ] || fail "round $round: no event"
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18541 + n % 2))
    (at "$port" "$token" teams.add_member "{\"id\":\"$team\",\"person\":\"owner@example.com\"}" >"$WORK/put-$n") &
    pids+=($!)
    coming=$([ $((n % 2)) = 0 ] && echo true || echo false)
    (at "$port" "$token" company_events.answer "{\"id\":\"$event\",\"coming\":$coming}" >"$WORK/answer-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  put=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/put-$n")" in
      200) put=$((put + 1)) ;;
      400 | 409) grep -qE '"(teams\.already_member|db\.conflict)"' "$WORK/put-$n" ||
        fail "round $round, put $n was refused with something else: $(head -1 "$WORK/put-$n")" ;;
      *) fail "round $round, put $n was answered $(tail -1 "$WORK/put-$n"): $(head -1 "$WORK/put-$n")" ;;
    esac
    [ "$(tail -1 "$WORK/answer-$n")" = 200 ] || grep -q '"db.conflict"' "$WORK/answer-$n" ||
      fail "round $round, answer $n was answered $(tail -1 "$WORK/answer-$n"): $(head -1 "$WORK/answer-$n")"
  done
  members=$(one "RETURN array::len(type::record('team', '$team').members);")
  answers=$(one "RETURN array::len(SELECT VALUE id FROM event_answer WHERE event = type::record('event', '$event'));")
  [ "$put" = 1 ] && [ "$members" = 1 ] && [ "$answers" = 1 ] ||
    fail "round $round: $put puts, $members members, $answers answers; not 1, 1 and 1"
  printf '  round %s: one member, one answer\n' "$round"
done

say "PASSED: a person on a team once, and one answer an event"
