#!/usr/bin/env bash
# The owner switching modules, eight writers at once, over two servers on one
# real database (spec 081).
#
# The rule: a module is on only with everything it depends on. Switching one
# off reads what is on and is refused while something needs it; switching one
# on writes it and what it needs. One person switching accounting off while
# another switched bank on, which needs it, would both pass their check — a
# read takes part in no conflict — and leave bank on with no books under it.
# Guard: the workspace's row in `entitlement_turn`, written first by every
# switch inside the switch's own transaction (`entitlement::TAKE_TURN`), so
# one of two at once goes again and reads what the other did. That the guard
# is what holds it is measured in the platform's
# `switching_a_module_off_while_another_needing_it_goes_on_leaves_neither_half`,
# with a pause inside the transaction that requests over a network seldom
# give: without the turn, every round there leaves bank on alone. Here it is
# the real path, at the real door, on a real database:
#
# - eight writers each round, four switching accounting off and four switching
#   bank on, over two servers: bank is never on without accounting, and every
#   answer is a yes or the rule's no.
# - a module switched on is sown as the workspace's own database user, which
#   may not define a sequence: the laboratory applied from the screen, its
#   samples, results and reports on and its methods sown.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-20}
# One owner from one address, two hundred switches in a minute: what is
# measured here is the rule, not the door's limit on one caller.
export XLARGE_RATE_PER_MINUTE=100000

# switch <port> <action> <context json> : the status alone
switch() {
  curl -s -m 60 -o "$WORK/last" -w '%{http_code}' -X POST "http://127.0.0.1:$1/api/v1/action" \
    -H 'content-type: application/json' -H "authorization: Bearer $TOKEN" \
    -d "{\"surfaceId\":\"\",\"action\":\"$2\",\"context\":$3}"
}

# on <module> : True or False, read from the platform's own database
on() {
  printf '%s\n' "SELECT VALUE enabled FROM entitlement WHERE tenant = 'acme' AND module = '$1';" |
    "$SURREAL" sql --endpoint "$DB" --user root --pass "$ROOT_PASS" \
      --ns yerly --db platform --json 2>/dev/null |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list) and found and isinstance(found[0], list): found = found[0]
print(found[0] if found else "none")'
}

build
start_database
workspace acme
serve acme 18451
serve acme 18452
TOKEN=$(sign_in 18451)
[ -n "$TOKEN" ] || fail "the owner could not sign in"

say "bank switched off, then $ROUNDS rounds of eight at once: four switch accounting off, four switch bank on"
[ "$(switch 18451 workspace.switch_off '{"id":"bank"}')" = 200 ] || fail "bank off: $(cat "$WORK/last")"
broken=0
for round in $(seq 1 "$ROUNDS"); do
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18451 + n % 2))
    if [ $((n % 2)) = 0 ]; then
      ( switch "$port" workspace.switch_off '{"id":"accounting"}' >"$WORK/round-$n" ) &
    else
      ( switch "$port" workspace.switch_on '{"id":"bank"}' >"$WORK/round-$n" ) &
    fi
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  for n in 1 2 3 4 5 6 7 8; do
    status=$(cat "$WORK/round-$n")
    case "$status" in
      200 | 400) ;;
      *) fail "round $round, writer $n was answered $status" ;;
    esac
  done
  accounting=$(on accounting)
  bank=$(on bank)
  if [ "$bank" = True ] && [ "$accounting" != True ]; then
    broken=$((broken + 1))
    echo "round $round: bank on, accounting $accounting"
  fi
  # Back to the start: bank off, accounting on.
  [ "$(switch 18451 workspace.switch_off '{"id":"bank"}')" = 200 ] || fail "bank off: $(cat "$WORK/last")"
  [ "$(switch 18452 workspace.switch_on '{"id":"accounting"}')" = 200 ] ||
    fail "accounting on: $(cat "$WORK/last")"
done
echo "rounds with bank on and no accounting: $broken of $ROUNDS"
[ "$broken" = 0 ] || fail "a module was left on without what it needs"

say "the laboratory applied from the screen, sown as the workspace's own user"
[ "$(switch 18451 workspace.apply '{"id":"kind.laboratory"}')" = 200 ] ||
  fail "the laboratory was not applied: $(cat "$WORK/last")"
cat "$WORK/last"
echo
for module in lab_methods lab_samples lab_results lab_reports customer_portal; do
  [ "$(on "$module")" = True ] || fail "$module is not on"
done
TOKEN=$(sign_in 18452)
[ "$(switch 18452 lab_methods.list '{}')" = 200 ] || fail "lab_methods.list: $(cat "$WORK/last")"
methods=$(python3 -c 'import json,sys; print(len(json.load(open(sys.argv[1]))["rows"]))' "$WORK/last")
echo "methods sown: $methods"
[ "$methods" = 3 ] || fail "the laboratory's three methods were not sown: $(cat "$WORK/last")"

say "the chain is whole"
chain=$(xl admin audit --tenant acme)
echo "$chain"
[[ "$chain" == *"whole: "* ]] || fail "the chain is not whole"
if grep -h "AUDIT NOT WRITTEN\|panicked" "$WORK"/serve-*.log; then fail "see above"; fi
say "passed"
