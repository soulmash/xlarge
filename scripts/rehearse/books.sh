#!/usr/bin/env bash
# The rules of the ledger and the bank that span several records, raced by
# eight writers at once over two servers on one real database (spec 071; ADR
# 0014, the write-skew rule of 2026-10-06, looking back at specs 027 and 028).
#
# Five races, each with the guard that keeps it named:
#
# - a posting held open while the owner closes its month: the posting is
#   refused. Guard: the month's key row, which every entry and every close or
#   reopening of that month writes.
# - seven postings into a month beside the owner closing it: none that landed
#   was written after the close. Guard: the same key row.
# - eight people confirming one bank line, each to another invoice of its
#   amount: one payment. Guard: the line's own row, written at the version the
#   person saw in the transaction that records the payment.
# - four confirming one line while four set it aside: it ends one way, and a
#   line set aside brought no payment. Guard: the same row.
# - eight moves of one cheque: one lands, the others are told it moved.
#   Guard: the cheque's own row, at its version and state.
#
# The in-memory tests race these twenty times each (`accounting/tests`,
# `bank/tests`); they cannot prove that two servers on one surrealkv store
# resolve two transactions writing one key the same way, which is a property
# of the store. Over-refusal fails as loudly as under-refusal.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
WRITERS=${WRITERS:-8}

refusal_code() { python3 -c 'import json,sys
try: print(json.load(sys.stdin).get("code",""))
except Exception: print("")'; }
must_work() {
  local what=$1 file=$2
  [ "$(tail -1 "$file")" = 200 ] || fail "$what: $(head -1 "$file")"
}
day() { python3 -c "import datetime,sys
print(datetime.datetime.now(datetime.timezone.utc).date() + datetime.timedelta(days=int(sys.argv[1])))" "$1"; }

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

# A month gone by, so it is not the month the workspace is in.
HELD=$(day -31 | cut -c1-7)

say "race 1 of 5: a posting held open while the owner closes $HELD"
read -r CASH CAPITAL < <(sql "SELECT VALUE record::id(id) FROM account WHERE code IN ['100', '500'] ORDER BY code;" |
  python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list) and found and isinstance(found[0], list): found = found[0]
print(" ".join(found))')
[ -n "$CASH" ] && [ -n "$CAPITAL" ] || fail "the chart has no 100 and 500"
# Straight to the store, so the transaction can be held open: no server runs
# it again, so with the guard the posting fails on the conflict and without it
# the posting lands in the month the owner closed while it was open.
sql "BEGIN; CREATE journal_entry SET number = 'HELD-1', day = '$HELD-15', period = '$HELD', description = 'held', source = 'manual', lines = [{ account: account:$CASH, debit: 5dec, credit: 0dec }, { account: account:$CAPITAL, debit: 0dec, credit: 5dec }], created_by = 'rehearsal'; SLEEP 1500ms; COMMIT;" >"$WORK/held" &
held_pid=$!
sleep 0.4
call 18412 "$TOKEN" accounting.close_period "{\"id\":\"$HELD\"}" >"$WORK/closed"
wait "$held_pid" || true
echo "the held posting was answered: $(head -c 300 "$WORK/held")"
must_work "the owner's close of $HELD" "$WORK/closed"
landed=$(count "SELECT count() AS n FROM journal_entry WHERE period = '$HELD' GROUP ALL;")
echo "entries in $HELD after the close: $landed"
[ "$landed" = 0 ] || fail "a posting held open landed in $HELD after the owner closed it: $(cat "$WORK/held")"

say "race 2 of 5: $((WRITERS - 1)) postings into a month beside the owner closing it, five months"
# The close sent a little later each month, so that it lands before, among
# and after the postings in turn.
round=0
for delay in 0 0.01 0.02 0.03 0.05; do
  round=$((round + 1))
  month=$(day $((-31 * (round + 2))) | cut -c1-7)
  args=()
  for n in $(seq 1 $((WRITERS - 1))); do
    args+=(accounting.add_entry "{\"day\":\"$month-1$n\",\"description\":\"race $n\",\"lines\":[{\"account\":\"100\",\"debit\":\"$n\"},{\"account\":\"500\",\"credit\":\"$n\"}]}")
  done
  (sleep "$delay"; call 18412 "$TOKEN" accounting.close_period "{\"id\":\"$month\"}" >"$WORK/close-$round") &
  close_pid=$!
  race "$WORK/postings-$round" "${args[@]}"
  wait "$close_pid"
  must_work "the owner's close of $month" "$WORK/close-$round"
  read -r landed refused < <(tally "$WORK/postings-$round" accounting.period_closed)
  echo "$month, the close after ${delay}s: $landed posted, $refused told the month is closed"
  [ $((landed + refused)) -eq $((WRITERS - 1)) ] || fail "an answer went missing"
  # An entry that landed committed before the close, or the close met it on
  # the key and ran again after it; so it was written first.
  late=$(count "SELECT count() AS n FROM journal_entry WHERE period = '$month' AND created_at > type::record('fiscal_period', '$month').closed_at GROUP ALL;")
  [ "$late" = 0 ] || fail "$late posting(s) landed in $month after the close"
  [ "$(count "SELECT count() AS n FROM journal_entry WHERE period = '$month' GROUP ALL;")" -eq "$landed" ] ||
    fail "the entries kept in $month are not the ones answered"
  call 18411 "$TOKEN" accounting.add_entry \
    "{\"day\":\"$month-20\",\"description\":\"after\",\"lines\":[{\"account\":\"100\",\"debit\":\"9\"},{\"account\":\"500\",\"credit\":\"9\"}]}" >"$WORK/after"
  [ "$(head -1 "$WORK/after" | refusal_code)" = accounting.period_closed ] ||
    fail "a posting after the close of $month was not refused: $(head -1 "$WORK/after")"
done

say "a customer, a bank account, and $((WRITERS + 1)) invoices of 1,200 lira"
call 18411 "$TOKEN" partners.create '{"name":"Deniz Su Ltd","kind":"customer"}' >"$WORK/customer"
must_work partners.create "$WORK/customer"
CUSTOMER=$(head -1 "$WORK/customer" | field id)
call 18411 "$TOKEN" bank.add_account \
  '{"name":"Main","bank":"Ziraat","iban":"TR33 0006 1005 1978 6457 8413 26","ledgerAccount":"102"}' >"$WORK/account"
must_work bank.add_account "$WORK/account"
ACCOUNT=$(head -1 "$WORK/account" | field id)
INVOICES=()
for n in $(seq 1 $((WRITERS + 1))); do
  call 18411 "$TOKEN" invoice.create "{\"partner\":\"$CUSTOMER\"}" >"$WORK/invoice"
  must_work "invoice.create $n" "$WORK/invoice"
  id=$(head -1 "$WORK/invoice" | field id)
  call 18411 "$TOKEN" invoice.add_line \
    "{\"id\":\"$id\",\"description\":\"Analysis\",\"qty\":\"1\",\"unitPrice\":\"1000\",\"vatCode\":\"KDV20\"}" >"$WORK/line"
  must_work "invoice.add_line $n" "$WORK/line"
  version=$(sql "SELECT version FROM type::record('invoice', '$id');" | one_number version)
  call 18411 "$TOKEN" invoice.issue "{\"id\":\"$id\",\"version\":$version}" >"$WORK/issued"
  must_work "invoice.issue $n" "$WORK/issued"
  INVOICES+=("$id")
done

# a_line <bank id> : a line of 1,200 lira in, today; answers its id.
a_line() {
  call 18411 "$TOKEN" bank.add_line \
    "{\"account\":\"$ACCOUNT\",\"bankId\":\"$1\",\"day\":\"$(day 0)\",\"amount\":\"1200\",\"description\":\"EFT\",\"counterparty\":\"Deniz Su\"}" >"$WORK/bank-line"
  must_work "bank.add_line $1" "$WORK/bank-line"
  head -1 "$WORK/bank-line" | field id
}
# live <bank id> : the payments still counting that the line brought.
live() { count "SELECT count() AS n FROM invoice_payment WHERE reference = '$1' AND voided_at = NONE GROUP ALL;"; }

say "race 3 of 5: $WRITERS people confirming one line, each to another invoice"
LINE=$(a_line B-1)
args=()
for n in $(seq 1 "$WRITERS"); do
  args+=(bank.confirm "{\"id\":\"$LINE\",\"version\":1,\"invoice\":\"${INVOICES[$((n - 1))]}\"}")
done
race "$WORK/confirms" "${args[@]}"
read -r landed refused < <(tally "$WORK/confirms" bank.stale bank.line_not_open bank.invoice_does_not_fit)
echo "confirmed: $landed, told the line moved: $refused"
[ "$landed" -eq 1 ] || fail "$landed confirms of one line landed; exactly one may"
paid=$(live B-1)
echo "payments the line brought: $paid"
[ "$paid" = 1 ] || fail "one line of 1,200 paid $paid invoices"

say "race 4 of 5: four confirming one line while four set it aside"
LINE=$(a_line B-2)
args=()
for n in $(seq 1 "$WRITERS"); do
  if [ $((n % 2)) = 0 ]; then
    args+=(bank.ignore "{\"id\":\"$LINE\",\"version\":1}")
  else
    args+=(bank.confirm "{\"id\":\"$LINE\",\"version\":1,\"invoice\":\"${INVOICES[$WRITERS]}\"}")
  fi
done
race "$WORK/either" "${args[@]}"
read -r landed refused < <(tally "$WORK/either" bank.stale bank.line_not_open bank.line_cannot_move bank.invoice_does_not_fit)
state=$(sql "SELECT state FROM type::record('bank_line', '$LINE');" | one_number state)
paid=$(live B-2)
echo "landed: $landed, refused: $refused, the line is $state with $paid payment(s)"
[ "$landed" -eq 1 ] || fail "$landed moves of one line landed; exactly one may"
case "$state" in
  matched) [ "$paid" = 1 ] || fail "matched with $paid payments" ;;
  ignored) [ "$paid" = 0 ] || fail "set aside with $paid payment(s) recorded from it" ;;
  *) fail "the line is $state" ;;
esac

say "race 5 of 5: $WRITERS moves of one cheque"
call 18411 "$TOKEN" bank.add_cheque \
  "{\"kind\":\"received\",\"partner\":\"$CUSTOMER\",\"bank\":\"Ziraat\",\"number\":\"001\",\"amount\":\"5000\",\"dueOn\":\"$(day 30)\"}" >"$WORK/cheque"
must_work bank.add_cheque "$WORK/cheque"
CHEQUE=$(head -1 "$WORK/cheque" | field id)
args=()
for n in $(seq 1 "$WRITERS"); do
  to=deposited
  [ $((n % 2)) = 0 ] && to=endorsed
  args+=(bank.move_cheque "{\"id\":\"$CHEQUE\",\"version\":1,\"from\":\"portfolio\",\"to\":\"$to\"}")
done
race "$WORK/cheques" "${args[@]}"
read -r landed refused < <(tally "$WORK/cheques" bank.stale)
echo "moved: $landed, told it moved: $refused"
[ "$landed" -eq 1 ] || fail "$landed moves of one cheque landed; exactly one may"
version=$(sql "SELECT version FROM type::record('cheque', '$CHEQUE');" | one_number version)
[ "$version" = 2 ] || fail "the cheque moved $((version - 1)) times"

say "the chain is whole"
chain=$(xl admin audit --tenant acme)
echo "$chain"
[[ "$chain" == *"whole: "* ]] || fail "the chain is not whole"
if grep -h "AUDIT NOT WRITTEN\|panicked" "$WORK"/serve-*.log; then fail "see above"; fi
say "passed"
