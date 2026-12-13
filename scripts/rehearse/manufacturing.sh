#!/usr/bin/env bash
# Manufacturing orders (spec 092): eight orders completing at once against
# components for five, over two servers on one real database.
#
# The rules: a shelf never goes below nought, and an order its components
# cannot cover leaves the shelf as it was and the order in progress. The
# guards: stock's own guard on every move, in the move's transaction, and the
# order's version, moved as it leaves progress.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000

build
start_database
workspace acme
serve acme 18321
serve acme 18322
TOKEN=$(sign_in 18321)
[ -n "$TOKEN" ] || fail "sign in"

field_of() { head -1 | python3 -c "import json,sys; print(json.load(sys.stdin).get('$1', ''))"; }

for sku in KIT PART; do
  status=$(call 18321 "$TOKEN" products.create "{\"sku\":\"$sku\",\"name\":\"$sku goods\",\"unit\":\"PCS\"}" | tail -1)
  [ "$status" = 200 ] || fail "no product $sku: $status"
done
bill=$(call 18321 "$TOKEN" manufacturing.add_bill '{"product":"KIT","name":"Kit"}')
bill_id=$(printf '%s' "$bill" | field_of id)
bill_version=$(printf '%s' "$bill" | field_of version)
status=$(call 18321 "$TOKEN" manufacturing.add_part \
  "{\"id\":\"$bill_id\",\"version\":$bill_version,\"product\":\"PART\",\"qty\":\"2\"}" | tail -1)
[ "$status" = 200 ] || fail "no component: $status"

on_shelf() {
  sql "RETURN math::sum(SELECT VALUE qty FROM stock_move WHERE product.sku = '$1' AND location.kind = 'internal');" |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list): found = found[-1]
print(found)'
}

say "$ROUNDS rounds: components for five, eight orders completing at once"
for round in $(seq 1 "$ROUNDS"); do
  status=$(call 18321 "$TOKEN" stock.receive \
    '{"sku":"PART","from":"SUPPLIER","to":"STOCK","qty":"10","value":"100"}' | tail -1)
  [ "$status" = 200 ] || fail "round $round: no components: $status"
  declare -a ORDERS VERSIONS
  for n in 1 2 3 4 5 6 7 8; do
    made=$(call 18321 "$TOKEN" manufacturing.make "{\"bill\":\"$bill_id\",\"qty\":\"1\"}")
    order=$(printf '%s' "$made" | field_of id)
    version=$(printf '%s' "$made" | field_of version)
    confirmed=$(call 18321 "$TOKEN" manufacturing.confirm "{\"id\":\"$order\",\"version\":$version}")
    version=$(printf '%s' "$confirmed" | field_of version)
    started=$(call 18321 "$TOKEN" manufacturing.start "{\"id\":\"$order\",\"version\":$version}")
    ORDERS[n]=$order
    VERSIONS[n]=$(printf '%s' "$started" | field_of version)
    [ -n "${VERSIONS[n]}" ] || fail "round $round: order $n not started: $started"
  done
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18321 + n % 2))
    (call "$port" "$TOKEN" manufacturing.complete \
      "{\"id\":\"${ORDERS[n]}\",\"version\":${VERSIONS[n]}}" >"$WORK/complete-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  completed=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/complete-$n")" in
      200) completed=$((completed + 1)) ;;
      400 | 409) grep -q '"stock\.' "$WORK/complete-$n" ||
        fail "round $round, order $n was refused with something other than the shelf: $(head -1 "$WORK/complete-$n")" ;;
      *) fail "round $round, order $n was answered $(tail -1 "$WORK/complete-$n"): $(head -1 "$WORK/complete-$n")" ;;
    esac
  done
  left=$(on_shelf PART)
  made=$(on_shelf KIT)
  [ "$completed" = 5 ] && [ "$left" = 0 ] && [ "$made" = "$((round * 5))" ] ||
    fail "round $round: $completed completed, $left components left and $made made, not 5, 0 and $((round * 5))"
  printf '  round %s: 5 completed, 3 refused, the shelf at nought\n' "$round"
done

say "PASSED: no shelf below nought, and no order completed twice"
