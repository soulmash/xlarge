#!/usr/bin/env bash
# The person who asked for a stocktake difference tries to approve it themselves
# at every door the product has, and is refused at every one. Then an agent
# carrying the manager's own authority tries, and is refused too. Then the
# manager approves in person, and the stock moves exactly once.
#
# Five doors, because a rule kept at one door is a rule for the people who use
# that door. The previous system's four-eyes check was one `if` in one HTTP
# route; this asks the same question over HTTP, through a screen, through the
# agent server an LLM drives, as the machine itself — which is what a job
# somebody schedules runs as — and through the agent server again with the
# manager's token.
#
# **Each door refuses with the word for its own reason, and only that word.**
# The asker at a person's door is refused as the asker; any agent is refused as
# not a person, whoever's token it carries — found by the attack of 2026-09-18,
# when a manager's agent could approve; the machine has no door at all. A
# different code at a door than the one expected is the finding, not a detail:
# it means the refusal came from somewhere else and the rule was not what
# stopped it. That is not hypothetical — the machine used to be refused by
# `fn::role_rank` failing to coerce NONE, a 500 that read as a bug and would
# have opened the moment somebody widened the function.
source "$(dirname "$0")/common.sh"

build
start_database
workspace acme
serve acme 18301
TOKEN=$(sign_in 18301)
[ -n "$TOKEN" ] || fail "sign in"

say "a warehouse, a keeper who may ask, and a manager who may decide"
for person in keeper:operator manager:manager; do
  IFS=: read -r who role <<<"$person"
  xl admin user invite --tenant acme --email "$who@example.com" --name "$who" --role "$role" \
    >/dev/null || fail "invite $who"
  xl admin user password --tenant acme --email "$who@example.com" \
    --password "a long enough password" >/dev/null || fail "password $who"
done

call 18301 "$TOKEN" products.create \
  '{"sku":"ACID-1","name":"Sulphuric acid","unit":"KG"}' >"$WORK/product"
[ "$(tail -1 "$WORK/product")" = 200 ] || fail "products.create: $(head -1 "$WORK/product")"

# STOCK and COUNT are among the six places a new workspace is given, and so is
# who decides a stocktake difference: a manager. Without a policy nothing could
# even be asked — a subject nobody configured is blocked rather than free — and
# this rehearsal used to write one by hand, which is the step no real
# workspace had a way to take.
policies=$(sql "SELECT count() AS n FROM approval_policy WHERE subject = 'stock.adjustment' GROUP ALL;" | one_number n)
[ "$policies" = 1 ] || fail "a new workspace should say who decides a stocktake difference, once: $policies"

KEEPER=$(action 18301 "" auth.sign_in \
  '{"email":"keeper@example.com","password":"a long enough password"}' | field token)
MANAGER=$(action 18301 "" auth.sign_in \
  '{"email":"manager@example.com","password":"a long enough password"}' | field token)
[ -n "$KEEPER" ] && [ -n "$MANAGER" ] || fail "the keeper or the manager could not sign in"

say "the keeper asks for two more than the books say"
call 18301 "$KEEPER" stock.ask_to_adjust \
  '{"sku":"ACID-1","from":"COUNT","to":"STOCK","qty":"2"}' >"$WORK/asked"
[ "$(tail -1 "$WORK/asked")" = 200 ] || fail "ask_to_adjust: $(head -1 "$WORK/asked")"
REQUEST=$(head -1 "$WORK/asked" | field request)
[ -n "$REQUEST" ] || fail "no request came back: $(head -1 "$WORK/asked")"

step_id() {
  echo "SELECT VALUE record::id(id) FROM approval_step
        WHERE request = approval_request:$REQUEST AND decision = NONE
        ORDER BY position ASC LIMIT 1;" |
    "$SURREAL" sql --endpoint "$DB" --user root --pass "$ROOT_PASS" --ns yerly --db t_acme --json 2>/dev/null |
    python3 -c '
import json, sys
found = json.load(sys.stdin)
while isinstance(found, list) and found:
    found = found[0]
print(found if isinstance(found, str) else "")'
}
STEP=$(step_id)
[ -n "$STEP" ] || fail "the request raised no step"

# How much stock there is, counted from the ledger. Never a fallback: a helper
# that answers 0 when it could not read is a helper that passes every assertion
# about an empty warehouse, which is most of them.
held() {
  sql "SELECT <string>math::sum(qty) AS q FROM stock_move
       WHERE location.kind = 'internal' GROUP ALL;" | one_number q
}

[ "$(held)" = "0" ] || fail "asking moved stock: the warehouse holds $(held)"

DECIDE="{\"step\":\"$STEP\",\"decision\":\"approved\"}"
codes=()

say "door 1 of 5: the API"
call 18301 "$KEEPER" approvals.decide "$DECIDE" >"$WORK/door1"
codes+=("$(head -1 "$WORK/door1" | field code)")

say "door 2 of 5: a screen"
# The same action with the surface named, which is the path a button takes: the
# permission is read off the screen rather than off the request.
curl -s -w '\n%{http_code}' -X POST "http://127.0.0.1:18301/api/v1/action" \
  -H 'content-type: application/json' -H "authorization: Bearer $KEEPER" \
  -d "{\"surfaceId\":\"approvals.inbox\",\"action\":\"approvals.decide\",\"context\":$DECIDE}" \
  >"$WORK/door2"
codes+=("$(head -1 "$WORK/door2" | field code)")

say "door 3 of 5: the agent server, driven as a client drives it"
AGENT=$(xl admin user agent-token --tenant acme --email keeper@example.com 2>/dev/null |
  grep -Eo '[A-Za-z0-9_.-]{24,}' | tail -1)
[ -n "$AGENT" ] || fail "no agent token for the keeper"
printf '%s\n' \
  "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"approvals_decide\",\"arguments\":$DECIDE}}" |
  "$BIN" --db "$DB" mcp --tenant acme --token "$AGENT" >"$WORK/door3" 2>>"$WORK/cli.log"
# The refusal travels inside the tool result, the way a client reads it.
codes+=("$(grep -Eo '"code":"[a-z_]+\.[a-z_]+"' "$WORK/door3" | head -1 |
  sed 's/.*:"//;s/"//')")

say "door 4 of 5: the machine, which is what a scheduled job runs as"
# There is no action that creates a job, so the asker cannot schedule one; what
# can be reached is the machine's own principal, which every job runs under.
# `xlarge-server admin` is that principal at a keyboard.
xl admin jobs run --tenant acme --key approvals.decide >"$WORK/door4" 2>&1 || true
door4=$(grep -Eo '"code":"[a-z_]+\.[a-z_]+"' "$WORK/door4" | head -1 | sed 's/.*:"//;s/"//')
if [ -z "$door4" ]; then
  # Nothing schedulable reaches a decision: there is no action that creates a
  # job, and no job in the build calls `approvals.decide`. A door that does not
  # exist is a stronger answer than a refusal, and it is recorded as its own
  # word rather than folded into the others.
  cat "$WORK/door4" | head -2
  door4=no-such-door
fi
codes+=("$door4")

say "door 5 of 5: the agent server again, with the manager's own token"
# The right person's authority, carried by something that is not a person. The
# second pair of eyes is a person's or it is nothing.
BOSS_AGENT=$(xl admin user agent-token --tenant acme --email manager@example.com 2>/dev/null |
  grep -Eo '[A-Za-z0-9_.-]{24,}' | tail -1)
[ -n "$BOSS_AGENT" ] || fail "no agent token for the manager"
printf '%s\n' \
  "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"approvals_decide\",\"arguments\":$DECIDE}}" |
  "$BIN" --db "$DB" mcp --tenant acme --token "$BOSS_AGENT" >"$WORK/door5" 2>>"$WORK/cli.log"
codes+=("$(grep -Eo '"code":"[a-z_]+\.[a-z_]+"' "$WORK/door5" | head -1 |
  sed 's/.*:"//;s/"//')")

say "what each door said"
expected=(
  approvals.asker_cannot_decide
  approvals.asker_cannot_decide
  approvals.a_person_decides
  no-such-door
  approvals.a_person_decides
)
refused=0
for i in "${!expected[@]}"; do
  printf '  door %d: %-34s expected %s\n' "$((i + 1))" "${codes[$i]:-(nothing)}" "${expected[$i]}"
  [ "${codes[$i]:-}" = "${expected[$i]}" ] && refused=$((refused + 1))
done
echo "refused at $refused doors of ${#expected[@]}, each for its own reason"
[ "$refused" -eq "${#expected[@]}" ] ||
  fail "a door answered other than for its own reason: ${codes[*]}"

[ "$(held)" = "0" ] || fail "a refused approval moved stock: the warehouse holds $(held)"

say "the manager approves, once"
call 18301 "$MANAGER" approvals.decide "$DECIDE" >"$WORK/yes"
[ "$(tail -1 "$WORK/yes")" = 200 ] || fail "the manager could not approve: $(head -1 "$WORK/yes")"
echo "the warehouse holds: $(held)"
[ "$(held)" = "2" ] || fail "the approved adjustment did not post exactly two"

say "and cannot approve it again"
call 18301 "$MANAGER" approvals.decide "$DECIDE" >"$WORK/again"
again=$(head -1 "$WORK/again" | field code)
echo "asked a second time: $again"
[ "$again" = approvals.already_resolved ] || fail "a resolved request was decided twice: $again"
[ "$(held)" = "2" ] || fail "deciding twice posted twice: the warehouse holds $(held)"

say "the chain names who decided"
chain=$(xl admin audit --tenant acme)
echo "$chain"
[[ "$chain" == *"whole: "* ]] || fail "the chain is not whole"
say "passed"
