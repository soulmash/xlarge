#!/usr/bin/env bash
# A group of workspaces: eight heads asking one workspace to join at once, over
# two servers on one real database (spec 083).
#
# The rule: a workspace is in one group at most, asked or a member. Guard: the
# unique index on `group_member.tenant`, which refuses the second row in the
# statement that writes it (`xlarge_platform::group::ask`). That the index is
# what holds it is measured in the platform's
# `eight_groups_asking_one_workspace_at_once_leave_it_in_one`; here it is the
# real path, at the real door, on a real database: each round eight heads ask
# one workspace over two servers, one is taken and seven told it is taken,
# and the workspace has one row.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-4}
export XLARGE_RATE_PER_MINUTE=100000

# serve_many <port> : one server for every workspace, each at its own name
serve_many() {
  "$BIN" --db "$DB" serve --domain g.test --port "$1" >"$WORK/serve-$1.log" 2>&1 &
  PIDS+=($!)
  wait_until_serving "$1" "$WORK/serve-$1.log"
}

# at <port> <workspace> <token or ""> <action> <context> : body, then status
at() {
  curl -s -m 60 -w '\n%{http_code}' -X POST "http://127.0.0.1:$1/api/v1/action" \
    -H "host: $(printf '%s' "$2" | tr '_' '-').g.test" -H 'content-type: application/json' \
    ${3:+-H "authorization: Bearer $3"} \
    -d "{\"surfaceId\":\"\",\"action\":\"$4\",\"context\":$5}"
}

# rows <workspace> : how many group rows name it
rows() {
  printf '%s\n' "RETURN array::len(SELECT VALUE id FROM group_member WHERE tenant = '$1');" |
    "$SURREAL" sql --endpoint "$DB" --user root --pass "$ROOT_PASS" \
      --ns yerly --db platform --json 2>/dev/null |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list): found = found[-1]
print(found)'
}

build
start_database
for n in 1 2 3 4 5 6 7 8; do workspace "head$n"; done
serve_many 18481
serve_many 18482
declare -a TOKENS
for n in 1 2 3 4 5 6 7 8; do
  TOKENS[n]=$(at 18481 "head$n" "" auth.sign_in \
    '{"email":"owner@example.com","password":"a long enough password"}' | head -1 | field token)
  [ -n "${TOKENS[n]}" ] || fail "head$n's owner could not sign in"
  status=$(at 18481 "head$n" "${TOKENS[n]}" workspace.group_form '{"name":"Group"}' | tail -1)
  [ "$status" = 200 ] || fail "head$n could not make a group: $status"
done

say "$ROUNDS rounds: eight heads ask one workspace at once over two servers"
for round in $(seq 1 "$ROUNDS"); do
  wanted="wanted$round"
  workspace "$wanted"
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18481 + n % 2))
    (at "$port" "head$n" "${TOKENS[n]}" workspace.group_ask "{\"workspace\":\"$wanted\"}" >"$WORK/ask-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  taken=0
  for n in 1 2 3 4 5 6 7 8; do
    status=$(tail -1 "$WORK/ask-$n")
    case "$status" in
      200) taken=$((taken + 1)) ;;
      400)
        grep -q '"group.taken"' "$WORK/ask-$n" ||
          fail "round $round, head$n was refused with something other than the rule: $(head -1 "$WORK/ask-$n")"
        ;;
      *) fail "round $round, head$n was answered $status: $(head -1 "$WORK/ask-$n")" ;;
    esac
  done
  kept=$(rows "$wanted")
  [ "$taken" = 1 ] && [ "$kept" = 1 ] ||
    fail "round $round: $taken asks were taken and $kept rows kept for one workspace, not 1"
  printf '  round %s: 1 taken, 7 told the workspace is taken\n' "$round"
done

say "PASSED: a workspace is asked by one group however many ask at once"
