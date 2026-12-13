#!/usr/bin/env bash
# Serial numbers (spec 093): eight receipts of one serial at once, over two
# servers on one real database, to two shelves.
#
# The rule: a serial is on one shelf at most. The guard: every move of a
# serial-kept product writes that serial's row in its own transaction, so two
# receipts of one serial collide and the second is judged after the first.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000

build
start_database
workspace acme
serve acme 18331
serve acme 18332
TOKEN=$(sign_in 18331)
[ -n "$TOKEN" ] || fail "sign in"

status=$(call 18331 "$TOKEN" products.create '{"sku":"PUMP","name":"Dosing pump","unit":"PCS"}' | tail -1)
[ "$status" = 200 ] || fail "no product: $status"
status=$(call 18331 "$TOKEN" stock.keep_by_serial '{"sku":"PUMP","serials":true}' | tail -1)
[ "$status" = 200 ] || fail "not kept by serial: $status"
status=$(call 18331 "$TOKEN" stock.add_location '{"code":"VAN","name":"Van","kind":"internal"}' | tail -1)
[ "$status" = 200 ] || fail "no second shelf: $status"

units() {
  sql "RETURN math::sum(SELECT VALUE qty FROM stock_move WHERE lot.code = '$1' AND location.kind = 'internal');" |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list): found = found[-1]
print(found)'
}

say "$ROUNDS rounds: eight receipts of one serial at once, to two shelves"
for round in $(seq 1 "$ROUNDS"); do
  serial="SN-$round"
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18331 + n % 2))
    shelf=$([ $((n % 2)) = 0 ] && echo STOCK || echo VAN)
    (call "$port" "$TOKEN" stock.receive \
      "{\"sku\":\"PUMP\",\"from\":\"SUPPLIER\",\"to\":\"$shelf\",\"qty\":\"1\",\"value\":\"300\",\"serials\":\"$serial\"}" \
      >"$WORK/receive-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  taken=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/receive-$n")" in
      200) taken=$((taken + 1)) ;;
      # Refused by the serial's rule, or, for a writer that met the others
      # on the serial's row for longer than the retries wait, as busy, try
      # again (spec 141; `db.conflict` before it): either way nothing was kept.
      400 | 503) grep -qE '"(stock\.serial_on_a_shelf|db\.busy)"' "$WORK/receive-$n" ||
        fail "round $round, receipt $n was refused with something other than the serial: $(head -1 "$WORK/receive-$n")" ;;
      *) fail "round $round, receipt $n was answered $(tail -1 "$WORK/receive-$n"): $(head -1 "$WORK/receive-$n")" ;;
    esac
  done
  on=$(units "$serial")
  [ "$taken" = 1 ] && [ "$on" = 1 ] ||
    fail "round $round: $taken receipts taken and $on units of $serial on the shelves, not 1 and 1"
  printf '  round %s: 1 taken, 7 refused, %s on one shelf\n' "$round" "$serial"
done

say "PASSED: a serial was never on two shelves"
