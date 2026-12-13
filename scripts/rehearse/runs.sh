#!/usr/bin/env bash
# The shop floor (spec 116): eight runs started at once on one work centre,
# for eight orders in progress, over two servers on one real database.
#
# The rule: a work centre has one open run at most. The guard: the centre's
# own row, whose open run every start writes in its transaction only where
# none is, so two at once meet on one key and the second, gone again, finds
# the run the first left.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000

build
start_database
workspace acme
serve acme 18581
serve acme 18582
TOKEN=$(sign_in 18581)
[ -n "$TOKEN" ] || fail "sign in"

field_of() { head -1 | python3 -c "import json,sys; print(json.load(sys.stdin).get('$1', ''))"; }

for sku in KIT PART; do
  status=$(call 18581 "$TOKEN" products.create "{\"sku\":\"$sku\",\"name\":\"$sku goods\",\"unit\":\"PCS\"}" | tail -1)
  [ "$status" = 200 ] || fail "no product $sku: $status"
done
centre=$(call 18581 "$TOKEN" manufacturing.add_centre '{"code":"PRESS","name":"Press","rate":"60","minutesADay":480}' | field_of id)
[ -n "$centre" ] || fail "no centre"
bill=$(call 18581 "$TOKEN" manufacturing.add_bill '{"product":"KIT","name":"Kit"}')
bill_id=$(printf '%s' "$bill" | field_of id)
bill_version=$(printf '%s' "$bill" | field_of version)
part=$(call 18581 "$TOKEN" manufacturing.add_part \
  "{\"id\":\"$bill_id\",\"version\":$bill_version,\"product\":\"PART\",\"qty\":\"1\"}")
bill_version=$(printf '%s' "$part" | python3 -c "import json,sys; print(json.loads(sys.stdin.readline())['version'])")
status=$(call 18581 "$TOKEN" manufacturing.add_step \
  "{\"id\":\"$bill_id\",\"version\":$bill_version,\"name\":\"Press\",\"centre\":\"PRESS\",\"minutes\":\"4\"}" | tail -1)
[ "$status" = 200 ] || fail "no step: $status"

say "$ROUNDS rounds: eight runs started at once on one centre"
for round in $(seq 1 "$ROUNDS"); do
  declare -a ORDERS
  for n in 1 2 3 4 5 6 7 8; do
    made=$(call 18581 "$TOKEN" manufacturing.make "{\"bill\":\"$bill_id\",\"qty\":\"10\"}")
    order=$(printf '%s' "$made" | field_of id)
    version=$(printf '%s' "$made" | field_of version)
    confirmed=$(call 18581 "$TOKEN" manufacturing.confirm "{\"id\":\"$order\",\"version\":$version}")
    version=$(printf '%s' "$confirmed" | field_of version)
    started=$(call 18581 "$TOKEN" manufacturing.start "{\"id\":\"$order\",\"version\":$version}")
    [ "$(printf '%s' "$started" | tail -1)" = 200 ] || fail "round $round: order $n not in progress: $started"
    ORDERS[n]=$order
  done
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18581 + n % 2))
    (call "$port" "$TOKEN" manufacturing.start_run \
      "{\"centre\":\"$centre\",\"order\":\"${ORDERS[n]}\"}" >"$WORK/run-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  started=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/run-$n")" in
      200) started=$((started + 1)) ;;
      400 | 409) grep -qE '"(manufacturing\.run_open|db\.conflict)"' "$WORK/run-$n" ||
        fail "round $round, start $n was refused with something else: $(head -1 "$WORK/run-$n")" ;;
      *) fail "round $round, start $n was answered $(tail -1 "$WORK/run-$n"): $(head -1 "$WORK/run-$n")" ;;
    esac
  done
  open=$(sql "RETURN array::len(SELECT VALUE id FROM mfg_run WHERE stopped_at = NONE);" | python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list): found = found[-1]
print(found)')
  [ "$started" = 1 ] && [ "$open" = 1 ] || fail "round $round: $started started, $open open; not one and one"
  status=$(call 18581 "$TOKEN" manufacturing.stop_run "{\"centre\":\"$centre\",\"good\":\"10\"}" | tail -1)
  [ "$status" = 200 ] || fail "round $round: the run did not stop: $status"
  printf '  round %s: one run started of eight, stopped again\n' "$round"
done

say "PASSED: one open run a work centre"
