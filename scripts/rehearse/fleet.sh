#!/usr/bin/env bash
# Fixed assets and vehicles (spec 114): eight hand-overs of one asset at once,
# and eight logbook entries of one vehicle at once, over two servers on one
# real database.
#
# The rules: an asset is in one person's custody at most, with one custody
# open; a vehicle's odometer never goes back. The guard of both: the asset's
# and the vehicle's own row, which every hand-over moves at the version read
# and every entry moves forward in its transaction, so two at once meet on
# one key and the second goes again and reads what the first wrote.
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

# one <statement> : the one value a statement answers
one() {
  sql "$1" | python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list): found = found[-1]
print(found)'
}

build
start_database
workspace acme
for module in employees assets vehicles; do
  xl admin entitlement grant --tenant acme --module "$module" --note "for a rehearsal" >/dev/null 2>&1 || true
done
serve_many 18571
serve_many 18572
token=$(at 18571 "" auth.sign_in '{"email":"owner@example.com","password":"a long enough password"}' | head -1 | field token)
[ -n "$token" ] || fail "the owner could not sign in"
cards=()
for n in 1 2 3 4 5 6 7 8; do
  card=$(at 18571 "$token" employees.create "{\"name\":\"Holder $n\"}" | head -1 | field id)
  [ -n "$card" ] || fail "no card $n"
  cards+=("$card")
done

say "$ROUNDS rounds: eight hand-overs of one asset at once, eight logbook entries of one vehicle"
for round in $(seq 1 "$ROUNDS"); do
  asset=$(at 18571 "$token" assets.create "{\"code\":\"R-$round\",\"name\":\"Round $round\",\"category\":\"other\",\"acquiredOn\":\"2026-01-10\",\"cost\":\"1000\",\"lifeMonths\":12}" | head -1 | field id)
  vehicle=$(at 18571 "$token" vehicles.create "{\"plate\":\"34 R $round\",\"make\":\"Fiat\",\"model\":\"Doblo\",\"year\":2022,\"odometer\":1000}" | head -1 | field id)
  [ -n "$asset" ] && [ -n "$vehicle" ] || fail "round $round: no asset or vehicle"
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18571 + n % 2))
    (at "$port" "$token" assets.hand_over "{\"id\":\"$asset\",\"version\":1,\"employee\":\"${cards[$((n - 1))]}\"}" >"$WORK/hand-$n") &
    pids+=($!)
    # Eight readings, out of order: some come after a higher one is kept.
    (at "$port" "$token" vehicles.add_log "{\"id\":\"$vehicle\",\"kind\":\"fuel\",\"odometer\":$((1000 + (n * 37 % 8) * 100)),\"litres\":\"10\"}" >"$WORK/log-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  handed=0
  logged=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/hand-$n")" in
      200) handed=$((handed + 1)) ;;
      400 | 409) grep -qE '"(assets\.stale|db\.conflict)"' "$WORK/hand-$n" ||
        fail "round $round, hand-over $n was refused with something else: $(head -1 "$WORK/hand-$n")" ;;
      *) fail "round $round, hand-over $n was answered $(tail -1 "$WORK/hand-$n"): $(head -1 "$WORK/hand-$n")" ;;
    esac
    case "$(tail -1 "$WORK/log-$n")" in
      200) logged=$((logged + 1)) ;;
      400 | 409) grep -qE '"(vehicles\.odometer_back|db\.conflict)"' "$WORK/log-$n" ||
        fail "round $round, entry $n was refused with something else: $(head -1 "$WORK/log-$n")" ;;
      *) fail "round $round, entry $n was answered $(tail -1 "$WORK/log-$n"): $(head -1 "$WORK/log-$n")" ;;
    esac
  done
  open=$(one "RETURN array::len(SELECT VALUE id FROM asset_custody WHERE asset = type::record('fixed_asset', '$asset') AND until_day = NONE);")
  [ "$handed" = 1 ] && [ "$open" = 1 ] || fail "round $round: $handed hand-overs kept, $open custody open; not one and one"
  # The entries kept, in the order they were written, never go back, and the
  # vehicle reads the highest.
  sql "SELECT VALUE odometer FROM vehicle_log WHERE vehicle = type::record('vehicle', '$vehicle') ORDER BY created_at;" >"$WORK/readings"
  last=$(one "RETURN (SELECT VALUE odometer FROM type::record('vehicle', '$vehicle'))[0];")
  python3 - "$WORK/readings" "$last" "$logged" <<'EOF2' || fail "round $round: the odometer went back: $(cat "$WORK/readings")"
import json, sys
found = json.load(open(sys.argv[1]))
while isinstance(found, list) and len(found) == 1 and isinstance(found[0], list): found = found[0]
readings = [int(x) for x in found]
assert len(readings) == int(sys.argv[3]), (readings, sys.argv[3])
assert readings == sorted(readings), readings
assert readings[-1] == int(sys.argv[2]), (readings, sys.argv[2])
EOF2
  printf '  round %s: one holder, %s entries kept in order, the odometer at %s\n' "$round" "$logged" "$last"
done

say "PASSED: one holder at a time, and the odometer never went back"
