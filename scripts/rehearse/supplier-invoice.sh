#!/usr/bin/env bash
# A supplier's invoice entered by eight people at once, over two servers on one
# real database (spec 079; ADR 0014, the write-skew rule of 2026-10-06).
#
# Two races, three rounds each, with the guard that keeps each named:
#
# - eight people entering the same invoice, one number, for what arrived on an
#   order: one lands; one invoice, its receipt billed once, its VAT told to the
#   books once. Guard: the unique index on the supplier and the number
#   (`purchase_invoice_number`), and the one on the receipt.
# - eight people entering eight numbers for an order's two receipts: one
#   lands, each receipt billed once. Guard: the unique index on the receipt
#   (`purchase_invoice_receipt_once`), every receipt written in the
#   transaction that writes the invoice.
#
# The in-memory test (`purchase/tests`) holds what one writer may and may not
# do; it cannot prove that two servers on one surrealkv store resolve two
# transactions writing one index key the same way, which is a property of the
# store. Over-refusal fails as loudly as under-refusal.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
WRITERS=${WRITERS:-8}
ROUNDS=${ROUNDS:-3}

refusal_code() { python3 -c 'import json,sys
try: print(json.load(sys.stdin).get("code",""))
except Exception: print("")'; }
must_work() {
  local what=$1 file=$2
  [ "$(tail -1 "$file")" = 200 ] || fail "$what: $(head -1 "$file")"
}

# race <file> <action> <context json>... : each context posted at once,
# alternating between the two servers; every answer on its own line, status,
# tab, body.
race() {
  local out=$1
  shift
  : >"$out"
  local n=0 pids=() action context
  while [ $# -gt 0 ]; do
    action=$1 context=$2
    shift 2
    n=$((n + 1))
    port=$((18411 + n % 2))
    (
      body=$(curl -s -m 30 -w '\n%{http_code}' -X POST "http://127.0.0.1:$port/api/v1/action" \
        -H 'content-type: application/json' -H "authorization: Bearer $TOKEN" \
        -d "{\"surfaceId\":\"\",\"action\":\"$action\",\"context\":$context}")
      printf '%s\t%s\n' "$(printf '%s' "$body" | tail -1)" "$(printf '%s' "$body" | head -1 | tr -d '\t')" >>"$out"
    ) &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
}

# tally <file> <allowed refusal code>... : prints "landed refused", fails on
# any other answer — a refusal with the wrong code is a different defect.
tally() {
  local file=$1 landed=0 refused=0
  shift
  while IFS=$'\t' read -r status body; do
    if [ "$status" = 200 ]; then
      landed=$((landed + 1))
    elif [[ " $* " == *" $(printf '%s' "$body" | refusal_code) "* ]]; then
      refused=$((refused + 1))
    else
      fail "an answer that was neither a write nor one of $*: $status $body"
    fi
  done <"$file"
  echo "$landed $refused"
}

# The count a `SELECT count() AS n … GROUP ALL` answered, 0 for no rows.
count() { sql "$1" | one_number n; }

build
start_database
workspace acme
serve acme 18411
serve acme 18412
TOKEN=$(sign_in 18411)
[ -n "$TOKEN" ] || fail "sign in"
TODAY=$(python3 -c 'import datetime; print(datetime.datetime.now(datetime.timezone.utc).date())')

say "a supplier, a product, and no tier, so an order is approved as it is sent"
sql "DELETE approval_policy WHERE subject = 'purchase.order';" >/dev/null
call 18411 "$TOKEN" partners.create '{"name":"Reagent Co","kind":"supplier"}' >"$WORK/supplier"
must_work partners.create "$WORK/supplier"
SUPPLIER=$(head -1 "$WORK/supplier" | field id)
call 18411 "$TOKEN" products.create '{"sku":"ACID","name":"Sulphuric acid","unit":"KG"}' >"$WORK/product"
must_work products.create "$WORK/product"

# an_order <receipts> : an approved order of ten kilograms at 100, received in
# that many parts; answers its id.
an_order() {
  call 18411 "$TOKEN" purchase.create_order "{\"partner\":\"$SUPPLIER\"}" >"$WORK/order"
  must_work purchase.create_order "$WORK/order"
  local id
  id=$(head -1 "$WORK/order" | field id)
  call 18411 "$TOKEN" purchase.add_line \
    "{\"id\":\"$id\",\"product\":\"ACID\",\"qty\":\"10\",\"unitPrice\":\"100\",\"vatCode\":\"KDV20A\"}" >"$WORK/line"
  must_work purchase.add_line "$WORK/line"
  local version line
  version=$(sql "SELECT version FROM type::record('purchase_order', '$id');" | one_number version)
  call 18411 "$TOKEN" purchase.submit "{\"id\":\"$id\",\"version\":$version}" >"$WORK/submitted"
  must_work purchase.submit "$WORK/submitted"
  line=$(sql "SELECT VALUE record::id(id) FROM purchase_order_line WHERE purchase_order = type::record('purchase_order', '$id');" |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list) and found and isinstance(found[0], list): found = found[0]
print(found[0])')
  for part in $(seq 1 "$1"); do
    call 18411 "$TOKEN" purchase.receive \
      "{\"id\":\"$line\",\"qty\":\"$((10 / $1))\",\"place\":\"STOCK\"}" >"$WORK/received"
    must_work "purchase.receive $part" "$WORK/received"
  done
  echo "$id"
}

for round in $(seq 1 "$ROUNDS"); do
  say "race 1, round $round of $ROUNDS: $WRITERS people entering one invoice for one receipt"
  ORDER=$(an_order 1)
  args=()
  for _ in $(seq 1 "$WRITERS"); do
    args+=(purchase.enter_invoice "{\"id\":\"$ORDER\",\"number\":\"SAME-$round\",\"day\":\"$TODAY\"}")
  done
  race "$WORK/same-$round" "${args[@]}"
  read -r landed refused < <(tally "$WORK/same-$round" \
    purchase.invoice_already_entered purchase.already_billed purchase.nothing_to_bill)
  echo "entered: $landed, refused: $refused"
  [ "$landed" -eq 1 ] || fail "$landed entries of one invoice landed; exactly one may"
  invoices=$(count "SELECT count() AS n FROM purchase_invoice WHERE purchase_order = type::record('purchase_order', '$ORDER') GROUP ALL;")
  [ "$invoices" = 1 ] || fail "$invoices invoices on one order"
  vat=$(count "SELECT count() AS n FROM _outbox WHERE name = 'books.entry_due' AND payload.kind = 'supplier.vat' AND payload.reference = 'SAME-$round' GROUP ALL;")
  [ "$vat" = 1 ] || fail "the books were told the invoice's VAT $vat times"

  say "race 2, round $round of $ROUNDS: $WRITERS numbers for one order's two receipts"
  ORDER=$(an_order 2)
  args=()
  for n in $(seq 1 "$WRITERS"); do
    args+=(purchase.enter_invoice "{\"id\":\"$ORDER\",\"number\":\"MANY-$round-$n\",\"day\":\"$TODAY\"}")
  done
  race "$WORK/many-$round" "${args[@]}"
  read -r landed refused < <(tally "$WORK/many-$round" purchase.already_billed purchase.nothing_to_bill)
  echo "entered: $landed, refused: $refused"
  [ "$landed" -eq 1 ] || fail "$landed invoices billed one order's receipts; exactly one may"
  billed=$(count "SELECT count() AS n FROM purchase_invoice_receipt WHERE invoice.purchase_order = type::record('purchase_order', '$ORDER') GROUP ALL;")
  [ "$billed" = 2 ] || fail "$billed receipts billed of two"
  invoices=$(count "SELECT count() AS n FROM purchase_invoice WHERE purchase_order = type::record('purchase_order', '$ORDER') GROUP ALL;")
  [ "$invoices" = 1 ] || fail "$invoices invoices billed one order's two receipts"
done

say "the chain is whole"
chain=$(xl admin audit --tenant acme)
echo "$chain"
[[ "$chain" == *"whole: "* ]] || fail "the chain is not whole"
if grep -h "AUDIT NOT WRITTEN\|panicked" "$WORK"/serve-*.log; then fail "see above"; fi
say "passed"
