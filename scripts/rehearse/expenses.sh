#!/usr/bin/env bash
# Expenses (spec 113): seven expenses added to one draft at the moment it is
# submitted, then eight approvals of it at once, over two servers on one real
# database.
#
# The rules: a submitted claim's lines never change (496), and a claim is
# approved once and so posted once (525). The guard: the claim's own row,
# which every line's transaction writes before it writes the line, and which
# the submit and the approval move at the version read, so two at once meet
# on one key and the second goes again and reads what the first wrote. What
# the submit kept as asked for is held to the lines kept.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-4}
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

# version <claim> : the claim's version now, read through the door
version() {
  at 18561 "$ada" expense.get "{\"id\":\"$1\"}" | head -1 | field version
}

build
start_database
workspace acme
for module in tax expense; do
  xl admin entitlement grant --tenant acme --module "$module" --note "for a rehearsal" >/dev/null 2>&1 || true
done
xl admin user invite --tenant acme --email ada@example.com --name ada --role operator >/dev/null ||
  fail "invite ada"
xl admin user password --tenant acme --email ada@example.com \
  --password "a long enough password" >/dev/null || fail "password ada"
serve_many 18561
serve_many 18562
owner=$(at 18561 "" auth.sign_in '{"email":"owner@example.com","password":"a long enough password"}' | head -1 | field token)
ada=$(at 18561 "" auth.sign_in '{"email":"ada@example.com","password":"a long enough password"}' | head -1 | field token)
[ -n "$owner" ] && [ -n "$ada" ] || fail "the owner or ada could not sign in"

say "$ROUNDS rounds: seven expenses and a submit at once, then eight approvals"
for round in $(seq 1 "$ROUNDS"); do
  claim=$(at 18561 "$ada" expense.create "{\"title\":\"Round $round\",\"period\":\"2026-10\"}" | head -1 | field id)
  [ -n "$claim" ] || fail "round $round: no claim"
  at 18561 "$ada" expense.add_line "{\"id\":\"$claim\",\"day\":\"2026-10-01\",\"category\":\"travel\",\"gross\":\"1\"}" |
    tail -1 | grep -q 200 || fail "round $round: the first expense was refused"
  seen=$(version "$claim")
  pids=()
  # Every other round the submit leaves first and the expenses a moment
  # after, so both sides of the race are run: one where an expense goes in
  # first and the submit is stale, one where the submit goes in first and
  # the expenses still on their way are refused.
  late=0
  [ $((round % 2)) = 0 ] && late=0.05
  (at 18562 "$ada" expense.submit "{\"id\":\"$claim\",\"version\":$seen}" >"$WORK/submit") &
  pids+=($!)
  for n in 1 2 3 4 5 6 7; do
    port=$((18561 + n % 2))
    (sleep "$late"; at "$port" "$ada" expense.add_line "{\"id\":\"$claim\",\"day\":\"2026-10-0$n\",\"category\":\"travel\",\"gross\":\"$((n * 10))\"}" >"$WORK/add-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  for n in 1 2 3 4 5 6 7; do
    case "$(tail -1 "$WORK/add-$n")" in
      200) ;;
      400 | 409) grep -qE '"(expense\.not_a_draft|db\.conflict)"' "$WORK/add-$n" ||
        fail "round $round, expense $n was refused with something else: $(head -1 "$WORK/add-$n")" ;;
      *) fail "round $round, expense $n was answered $(tail -1 "$WORK/add-$n"): $(head -1 "$WORK/add-$n")" ;;
    esac
  done
  case "$(tail -1 "$WORK/submit")" in
    200) submitted="at once" ;;
    400 | 409) grep -qE '"(expense\.stale|db\.conflict)"' "$WORK/submit" ||
      fail "round $round, the submit was refused with something else: $(head -1 "$WORK/submit")"
      # An expense went in first: submitted again at what it is now.
      at 18561 "$ada" expense.submit "{\"id\":\"$claim\",\"version\":$(version "$claim")}" |
        tail -1 | grep -q 200 || fail "round $round: the second submit was refused"
      submitted="after" ;;
    *) fail "round $round, the submit was answered $(tail -1 "$WORK/submit"): $(head -1 "$WORK/submit")" ;;
  esac
  asked=$(one "RETURN <string> (SELECT VALUE asked FROM type::record('expense_claim', '$claim'))[0];")
  lines=$(one "RETURN <string> math::sum(SELECT VALUE gross FROM expense_line WHERE claim = type::record('expense_claim', '$claim'));")
  python3 -c 'import sys; from decimal import Decimal as D; sys.exit(0 if D(sys.argv[1]) == D(sys.argv[2]) else 1)' "$asked" "$lines" ||
    fail "round $round: asked for $asked, the lines say $lines"

  seen=$(version "$claim")
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18561 + n % 2))
    (at "$port" "$owner" expense.approve "{\"id\":\"$claim\",\"version\":$seen}" >"$WORK/approve-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  approved=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/approve-$n")" in
      200) approved=$((approved + 1)) ;;
      400 | 409) grep -qE '"(expense\.stale|expense\.not_now|db\.conflict)"' "$WORK/approve-$n" ||
        fail "round $round, approval $n was refused with something else: $(head -1 "$WORK/approve-$n")" ;;
      *) fail "round $round, approval $n was answered $(tail -1 "$WORK/approve-$n"): $(head -1 "$WORK/approve-$n")" ;;
    esac
  done
  posted=$(one "RETURN array::len(SELECT VALUE id FROM _outbox WHERE name = 'books.entry_due' AND string::starts_with(payload.document, 'expense:$claim:'));")
  [ "$approved" = 1 ] && [ "$posted" = 1 ] ||
    fail "round $round: $approved approvals and $posted entries due; not one and one"
  printf '  round %s: submitted %s, asked for %s as the lines say, approved and due once\n' \
    "$round" "$submitted" "$asked"
done

say "PASSED: no expense slips into a submitted claim, and a claim is approved once"
