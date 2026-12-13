#!/usr/bin/env bash
# The owner's own takeout, eight asks at once over two servers on one real
# database, and the file made, downloaded and restored (spec 082).
#
# The rule: one takeout a workspace a day. The ask reads whether one was asked
# today and then writes one; a read takes part in no conflict, so eight at
# once would each read none. Guard: the unique index on the workspace and its
# day (`owner_takeout_day`), which refuses the second row in the statement
# that writes it. That the index is what holds it is measured in the
# platform's `eight_asks_at_once_make_one_takeout`, with a pause between the
# check and the row; here it is the real path, at the real door, on a real
# database:
#
# - each round, eight asks at once from the owner over two servers: one is
#   taken and seven are told one was asked today, and the workspace has one;
# - the one made by a server's own loop, downloaded through the file route,
#   in the chain, and restored by `tenant import` into a new workspace.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-4}
export XLARGE_RATE_PER_MINUTE=100000

# platform <statement> : one statement against the platform's own database
platform() {
  printf '%s\n' "$1" |
    "$SURREAL" sql --endpoint "$DB" --user root --pass "$ROOT_PASS" \
      --ns yerly --db platform --json 2>/dev/null |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list) and len(found) == 1: found = found[0]
print(found)'
}

build
start_database
workspace acme
serve acme 18471
serve acme 18472
TOKEN=$(sign_in 18471)
[ -n "$TOKEN" ] || fail "the owner could not sign in"

say "$ROUNDS rounds of eight asks at once over two servers"
for round in $(seq 1 "$ROUNDS"); do
  # Each round on a clean slate: the day's one is the rule being measured.
  platform "DELETE owner_takeout;" >/dev/null
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18471 + n % 2))
    (call "$port" "$TOKEN" workspace.takeout_ask '{}' >"$WORK/ask-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  taken=0
  for n in 1 2 3 4 5 6 7 8; do
    status=$(tail -1 "$WORK/ask-$n")
    case "$status" in
      200) taken=$((taken + 1)) ;;
      400)
        grep -q '"takeout.today"' "$WORK/ask-$n" ||
          fail "round $round, ask $n was refused with something other than the rule: $(head -1 "$WORK/ask-$n")"
        ;;
      *) fail "round $round, ask $n was answered $status: $(head -1 "$WORK/ask-$n")" ;;
    esac
  done
  kept=$(platform "RETURN array::len(SELECT VALUE id FROM owner_takeout WHERE tenant = 'acme');")
  [ "$taken" = 1 ] && [ "$kept" = 1 ] ||
    fail "round $round: $taken asks were taken and $kept takeouts kept, not 1"
  printf '  round %s: 1 taken, 7 told one was asked today\n' "$round"
done

say "the last one made by a server's loop, downloaded, in the chain, and restored"
id=""
for _ in $(seq 1 60); do
  id=$(platform "RETURN (SELECT VALUE record::id(id) FROM owner_takeout WHERE tenant = 'acme' AND state = 'ready')[0];")
  [ -n "$id" ] && [ "$id" != "None" ] && [ "$id" != "null" ] && break
  sleep 1
done
[ -n "$id" ] && [ "$id" != "None" ] && [ "$id" != "null" ] || fail "no takeout was made in a minute"
status=$(curl -s -o "$WORK/acme.xlarge" -w '%{http_code}' \
  "http://127.0.0.1:18472/api/v1/export/workspace.takeout_file?shape=file&about=$id" \
  -H "authorization: Bearer $TOKEN")
[ "$status" = 200 ] || fail "the download was answered $status: $(head -c 300 "$WORK/acme.xlarge")"
head -c 400 "$WORK/acme.xlarge" | grep -q 'xlarge-takeout/' || fail "the download is not a takeout"
downloaded=$(sql "RETURN array::len(SELECT VALUE id FROM audit WHERE action = 'takeout.downloaded');")
printf '%s' "$downloaded" | grep -q '1' || fail "the download is not in the chain: $downloaded"
xl admin tenant import --tenant acme_back --file "$WORK/acme.xlarge" >/dev/null || fail "the takeout did not restore"
people=$(sql "RETURN array::len(SELECT VALUE id FROM app_user);" acme_back)
printf '%s' "$people" | grep -q '[1-9]' || fail "the restored workspace has nobody in it: $people"
printf '  %s bytes, downloaded once, restored as acme_back with its people\n' "$(wc -c <"$WORK/acme.xlarge" | tr -d ' ')"

say "PASSED: one takeout a day however many ask at once, and it restores"
