#!/usr/bin/env bash
# Six processes bring one workspace up at the same moment, four times over, and
# every one of them goes on.
#
# Found (Yerly, 2026-10-05): a server and its backup booting together made the
# workspace's database and its user at once, SurrealDB 3.3.0 answered the second
# with a conflict, and one of the two exited — five of six here. And both wrote
# one probe file into the shared file folder, so one removed the other's and
# refused to start.
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-4}
AT_ONCE=${AT_ONCE:-6}

build
start_database
xl admin tenant create --tenant acme --name acme --owner owner@example.com >/dev/null ||
  fail "tenant create"

for round in $(seq 1 "$ROUNDS"); do
  pids=()
  for n in $(seq 1 "$AT_ONCE"); do
    "$BIN" --db "$DB" admin tenant create --tenant acme --name acme --owner owner@example.com \
      >"$WORK/boot-$round-$n.log" 2>&1 &
    pids+=($!)
  done
  failed=0
  for pid in "${pids[@]}"; do wait "$pid" || failed=$((failed + 1)); done
  echo "round $round: $((AT_ONCE - failed)) of $AT_ONCE went on"
  if [ "$failed" -gt 0 ]; then
    tail -q -n 1 "$WORK"/boot-"$round"-*.log | sort | uniq -c
    fail "$failed of $AT_ONCE boots stopped"
  fi
done
