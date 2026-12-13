#!/usr/bin/env bash
# Subcontracting (spec 117): one order sent eight times at once, then received
# eight times at once, over two servers on one real database.
#
# The rule: an order's components leave the shelf once and its goods come
# back once. The guard: the order's own row, moved to sending or receiving at
# the version read before anything of stock's moves, so two at once meet on
# one key and the second finds the order moved on.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000

build
start_database
workspace acme
serve acme 18591
serve acme 18592
TOKEN=$(sign_in 18591)
[ -n "$TOKEN" ] || fail "sign in"

field_of() { head -1 | python3 -c "import json,sys; print(json.load(sys.stdin).get('$1', ''))"; }
on_hand() {
  sql "SELECT <int> math::sum(qty) AS n FROM stock_on_hand
         WHERE product.sku = '$1' AND location.code = '$2' GROUP ALL;" | one_number n
}

for sku in KIT PART; do
  status=$(call 18591 "$TOKEN" products.create "{\"sku\":\"$sku\",\"name\":\"$sku goods\",\"unit\":\"PCS\"}" | tail -1)
  [ "$status" = 200 ] || fail "no product $sku: $status"
done
status=$(call 18591 "$TOKEN" stock.receive \
  '{"sku":"PART","from":"SUPPLIER","to":"STOCK","qty":"1000","value":"10000"}' | tail -1)
[ "$status" = 200 ] || fail "no parts on the shelf: $status"
bill=$(call 18591 "$TOKEN" manufacturing.add_bill '{"product":"KIT","name":"Kit"}')
bill_id=$(printf '%s' "$bill" | field_of id)
bill_version=$(printf '%s' "$bill" | field_of version)
status=$(call 18591 "$TOKEN" manufacturing.add_part \
  "{\"id\":\"$bill_id\",\"version\":$bill_version,\"product\":\"PART\",\"qty\":\"2\"}" | tail -1)
[ "$status" = 200 ] || fail "no part on the bill: $status"
partner=$(call 18591 "$TOKEN" partners.create '{"name":"Painter Ltd","kind":"supplier"}' | field_of id)
[ -n "$partner" ] || fail "no supplier"
registered=$(call 18591 "$TOKEN" subcontracting.register "{\"partner\":\"$partner\"}")
painter=$(printf '%s' "$registered" | field_of id)
place=$(printf '%s' "$registered" | field_of place)
[ -n "$painter" ] && [ -n "$place" ] || fail "no subcontractor: $registered"

# Eight at once of one move; one may pass, the rest are told it moved on.
at_once() {
  local action=$1 id=$2 version=$3 round=$4
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18591 + n % 2))
    (call "$port" "$TOKEN" "$action" "{\"id\":\"$id\",\"version\":$version}" >"$WORK/move-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  passed=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/move-$n")" in
      200) passed=$((passed + 1)); cp "$WORK/move-$n" "$WORK/moved" ;;
      400 | 409) grep -qE '"(subcontracting\.(stale|not_now)|db\.conflict)"' "$WORK/move-$n" ||
        fail "round $round, $action $n was refused with something else: $(head -1 "$WORK/move-$n")" ;;
      *) fail "round $round, $action $n was answered $(tail -1 "$WORK/move-$n"): $(head -1 "$WORK/move-$n")" ;;
    esac
  done
  [ "$passed" = 1 ] || fail "round $round: $passed of eight ${action}s passed, not one"
}

say "$ROUNDS rounds: an order of ten kits sent eight times at once, then received eight times"
for round in $(seq 1 "$ROUNDS"); do
  made=$(call 18591 "$TOKEN" subcontracting.create \
    "{\"subcontractor\":\"$painter\",\"bill\":\"$bill_id\",\"qty\":\"10\",\"fee\":\"5\"}")
  order=$(printf '%s' "$made" | field_of id)
  version=$(printf '%s' "$made" | field_of version)
  [ -n "$order" ] || fail "round $round: no order: $made"
  at_once subcontracting.send "$order" "$version" "$round"
  away=$(on_hand PART "$place")
  [ "$away" = 20 ] || fail "round $round: $away parts at the painter's, not 20"
  version=$(field_of version <"$WORK/moved")
  at_once subcontracting.receive "$order" "$version" "$round"
  away=$(on_hand PART "$place")
  kits=$(on_hand KIT STOCK)
  [ "$away" = 0 ] && [ "$kits" = $((10 * round)) ] ||
    fail "round $round: $away parts left at the painter's and $kits kits on the shelf"
  printf '  round %s: sent once and received once of eight each; %s kits on the shelf\n' "$round" "$kits"
done

say "PASSED: a subcontract order's components leave once and its goods come back once"
