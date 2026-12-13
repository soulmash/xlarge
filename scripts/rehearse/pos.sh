#!/usr/bin/env bash
# The counter sale (spec 088): eight tills selling the last five units at
# once, over two servers on one real database.
#
# The rules: a shelf never goes below nought, and a sale the shelf cannot
# cover leaves it as it was (docs/invariants.md 243, 256); the sales' numbers
# have no gap. Guards: stock's own guard on every move, in the move's
# transaction, and the workspace's series, taken in the transaction that moves
# a sale out of its draft. A sale that took a number and could not be covered
# keeps it, failed, so the series has no hole.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000
# The counter sale is held back unless the server offers it.
export XLARGE_POS=on

build
start_database
workspace acme
serve acme 18301
serve acme 18302
TOKEN=$(sign_in 18301)
[ -n "$TOKEN" ] || fail "sign in"

field_of() { head -1 | python3 -c "import json,sys; print(json.load(sys.stdin).get('$1', ''))"; }

product=$(call 18301 "$TOKEN" products.create '{"sku":"PAPER","name":"Filter paper","unit":"PCS"}' | field_of id)
[ -n "$product" ] || fail "no product"
status=$(call 18301 "$TOKEN" sales.set_price "{\"id\":\"product:$product\",\"price\":\"100\",\"vat\":\"KDV20\"}" | tail -1)
[ "$status" = 200 ] || fail "no list price: $status"
declare -a TILLS
for n in 1 2 3 4 5 6 7 8; do
  TILLS[n]=$(call 18301 "$TOKEN" pos.add_till "{\"name\":\"Till $n\",\"shelf\":\"STOCK\"}" | field_of id)
  [ -n "${TILLS[n]}" ] || fail "no till $n"
done

on_shelf() {
  sql "RETURN math::sum(SELECT VALUE qty FROM stock_move WHERE location = stock_location:STOCK OR location.code = 'STOCK');" |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list): found = found[-1]
print(found)'
}

say "$ROUNDS rounds: five on the shelf, eight tills selling one each at once"
for round in $(seq 1 "$ROUNDS"); do
  status=$(call 18301 "$TOKEN" stock.receive \
    '{"sku":"PAPER","from":"SUPPLIER","to":"STOCK","qty":"5"}' | tail -1)
  [ "$status" = 200 ] || fail "round $round: the shelf could not be stocked: $status"
  declare -a SALES VERSIONS
  for n in 1 2 3 4 5 6 7 8; do
    opened=$(call 18301 "$TOKEN" pos.open_sale "{\"till\":\"${TILLS[n]}\"}")
    sale=$(printf '%s' "$opened" | field_of id)
    version=$(printf '%s' "$opened" | field_of version)
    lined=$(call 18301 "$TOKEN" pos.add_line "{\"id\":\"$sale\",\"version\":$version,\"product\":\"PAPER\",\"qty\":\"1\"}")
    SALES[n]=$sale
    VERSIONS[n]=$(printf '%s' "$lined" | field_of version)
    [ -n "${VERSIONS[n]}" ] || fail "round $round: sale $n has no line: $lined"
  done
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18301 + n % 2))
    (call "$port" "$TOKEN" pos.complete \
      "{\"id\":\"${SALES[n]}\",\"version\":${VERSIONS[n]},\"cash\":\"120\"}" >"$WORK/complete-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  completed=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/complete-$n")" in
      200) completed=$((completed + 1)) ;;
      400 | 409) grep -q '"stock\.' "$WORK/complete-$n" ||
        fail "round $round, sale $n was refused with something other than the shelf: $(head -1 "$WORK/complete-$n")" ;;
      *) fail "round $round, sale $n was answered $(tail -1 "$WORK/complete-$n"): $(head -1 "$WORK/complete-$n")" ;;
    esac
  done
  left=$(on_shelf)
  [ "$completed" = 5 ] && [ "$left" = 0 ] ||
    fail "round $round: $completed sales completed and $left left on the shelf, not 5 and 0"
  printf '  round %s: 5 sold, 3 refused, the shelf at nought\n' "$round"
done

numbers=$(sql "SELECT VALUE code FROM pos_sale WHERE code != NONE ORDER BY code;" |
  python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list) and found and isinstance(found[0], list): found = found[-1]
print(" ".join(found))')
expected=$(for n in $(seq 1 $((ROUNDS * 8))); do printf 'SAT-%s-%04d ' "$(date +%Y)" "$n"; done | sed 's/ $//')
[ "$numbers" = "$expected" ] || fail "the numbers have a hole: $numbers"
printf '  %s numbers, none missing\n' "$((ROUNDS * 8))"

say "PASSED: never below nought, and no hole in the numbers"
