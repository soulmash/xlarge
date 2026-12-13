#!/usr/bin/env bash
# Fifty people listening to the bell at once, then leaving. The database holds
# one live query for all of them while they listen and none after.
#
# Found: a closed bell left its live query behind for ever, because the driver
# ended it from a session that did not own it. And a query per listener made
# every notification fifty messages on the connection every request shares
# (spec 032's lesson; `just rehearse bell`).
source "$(dirname "$0")/common.sh"
LISTENERS=${LISTENERS:-50}

build
start_database
workspace acme
serve acme 18111
TOKEN=$(sign_in 18111)
[ -n "$TOKEN" ] || fail "sign in"

before=$(live_queries acme notification)
listening=()
for _ in $(seq 1 "$LISTENERS"); do
  ticket=$(action 18111 "$TOKEN" notify.ticket '{}' | field ticket)
  curl -s -N -m 60 -o /dev/null "http://127.0.0.1:18111/api/v1/events?ticket=$ticket" &
  listening+=($!)
done
sleep 3
during=$(live_queries acme notification)
for pid in "${listening[@]}"; do kill "$pid" 2>/dev/null; done
wait "${listening[@]}" 2>/dev/null
sleep 3
after=$(live_queries acme notification)

echo "live queries: $before before, $during while $LISTENERS listen, $after after"
[ "$during" -eq 1 ] || fail "everybody listening should share one"
[ "$after" -eq 0 ] || fail "listeners who left should hold none"
if grep -h "ERROR\|not ready yet" "$WORK/serve-18111.log"; then fail "see above"; fi
say "passed"
