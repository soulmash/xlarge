#!/usr/bin/env bash
# Appointments (spec 125): eight bookings at once for a slot's last place,
# one customer booking one slot eight times at once, and eight bookings at
# once naming one person at one time, over two servers on one real database.
#
# The rules: a slot never holds more than its capacity; a customer holds a
# slot once; whoever takes an appointment is never booked twice at once. The
# guards: the slot's own row, its count taken where a place is left in the
# statement that books; a unique key on the booking while it is booked; and
# the person's day's row, touched by every booking that names them, so two
# at once meet there and the second sees the first.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000

build
start_database
workspace acme
serve acme 18621
serve acme 18622
TOKEN=$(sign_in 18621)
[ -n "$TOKEN" ] || fail "sign in"

field_of() { head -1 | python3 -c "import json,sys; print(json.load(sys.stdin).get('$1', ''))"; }
call 18621 "$TOKEN" identity.invite '{"email":"ada@example.com","name":"Ada","role":"staff"}' >/dev/null

a_type() {
  call 18621 "$TOKEN" appointment.create_type \
    "{\"name\":\"$1\",\"minutes\":30,\"capacity\":$2,\"weekdays\":\"1-7\",\"opens\":\"09:00\",\"closes\":\"17:00\"}" |
    field_of id
}
a_partner() {
  call 18621 "$TOKEN" partners.create "{\"name\":\"$1\",\"kind\":\"customer\"}" | field_of id
}
booked_at() {
  sql "SELECT count() AS n FROM appointment WHERE kind = type::record('appointment_type', '$1') AND state = 'booked' GROUP ALL;" |
    one_number n
}

# Eight bookings at once, each given as `partner taker`; prints how many passed.
at_once() {
  local kind=$1 start=$2 round=$3
  shift 3
  local pids=() n=0
  for pair in "$@"; do
    n=$((n + 1))
    set -- $pair
    local port=$((18621 + n % 2))
    local taker=""
    [ "$2" != "-" ] && taker=",\"taker\":\"$2\""
    (call "$port" "$TOKEN" appointment.create \
      "{\"kind\":\"$kind\",\"partner\":\"$1\",\"startsAt\":\"$start\"$taker}" >"$WORK/book-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  local passed=0
  for m in $(seq 1 "$n"); do
    case "$(tail -1 "$WORK/book-$m")" in
      200) passed=$((passed + 1)) ;;
      400 | 409) grep -qE '"(appointment\.(full|booked_already|taker_busy)|db\.conflict)"' "$WORK/book-$m" ||
        fail "round $round, booking $m was refused with something else: $(head -1 "$WORK/book-$m")" ;;
      *) fail "round $round, booking $m was answered $(tail -1 "$WORK/book-$m"): $(head -1 "$WORK/book-$m")" ;;
    esac
  done
  echo "$passed"
}

say "$ROUNDS rounds: a slot's last place, one customer's slot, one person's time"
for round in $(seq 1 "$ROUNDS"); do
  # A day of its own each round: one person is busy at a time once.
  day="2030-01-$((10 + round))"
  partners=()
  for n in 1 2 3 4 5 6 7 8 9; do partners+=("$(a_partner "Customer $round-$n")"); done

  # A slot of two with one place taken: eight at once for the last.
  kind=$(a_type "Two at once $round" 2)
  call 18621 "$TOKEN" appointment.create \
    "{\"kind\":\"$kind\",\"partner\":\"${partners[8]}\",\"startsAt\":\"${day}T09:00\"}" |
    tail -1 | grep -q 200 || fail "round $round: the first booking"
  pairs=()
  for n in 0 1 2 3 4 5 6 7; do pairs+=("${partners[$n]} -"); done
  passed=$(at_once "$kind" "${day}T09:00" "$round" "${pairs[@]}")
  [ "$passed" = 1 ] || fail "round $round: $passed of eight took the last place"
  [ "$(booked_at "$kind")" = 2 ] || fail "round $round: a slot of two holds $(booked_at "$kind")"
  taken=$(sql "SELECT VALUE taken FROM type::record('appointment_slot', ['$kind', '${day}T06:00:00Z']);" |
    python3 -c '
import json, sys
v = json.load(sys.stdin)
while isinstance(v, list) and v:
    v = v[0]
print(v)')
  [ "$taken" = 2 ] || fail "round $round: the slot's row counts $taken"

  # One customer, one slot, eight times at once.
  kind=$(a_type "One customer $round" 8)
  pairs=()
  for _ in 1 2 3 4 5 6 7 8; do pairs+=("${partners[0]} -"); done
  passed=$(at_once "$kind" "${day}T10:00" "$round" "${pairs[@]}")
  [ "$passed" = 1 ] || fail "round $round: one customer holds the slot $passed times"

  # One person, one time, eight bookings at once.
  kind=$(a_type "One person $round" 8)
  pairs=()
  for n in 0 1 2 3 4 5 6 7; do pairs+=("${partners[$n]} ada@example.com"); done
  passed=$(at_once "$kind" "${day}T11:00" "$round" "${pairs[@]}")
  [ "$passed" = 1 ] || fail "round $round: Ada takes $passed appointments at once"
  printf '  round %s: one of eight for the last place, one for one customer, one for one person\n' "$round"
done

say "PASSED: a slot never past its capacity, a customer a slot once, a person one appointment at a time"
