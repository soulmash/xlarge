#!/usr/bin/env bash
# A server with the help on and its model for search by meaning boots, reads
# every article into vectors in the background, and says so, as the demo and
# the hosted servers do.
#
# Found (the demo, 2026-10-08): the articles were read before the server had
# said which product it serves, so the reading panicked at boot and the first
# person to search waited for all of it. The tests never saw it: every fixture
# says which product it is before anything else.
source "$(dirname "$0")/common.sh"

build
folder="$(cd "$ROOT" && just meaning-model)" || fail "the model could not be fetched"
env -u XLARGE_DB_USER -u XLARGE_DB_PASS RUST_LOG=info XLARGE_HELPER=on XLARGE_MEANING_MODEL="$folder" \
  "$BIN" --db mem:// serve --port 18132 >"$WORK/serve-18132.log" 2>&1 &
PIDS+=($!)
wait_until_serving 18132 "$WORK/serve-18132.log"
# Every article turned into vectors takes 9 s in a release build on an
# Apple-silicon laptop and minutes in a debug one.
for _ in $(seq 1 900); do
  grep -q 'panicked' "$WORK/serve-18132.log" && fail "a panic at boot: $(grep -A1 'panicked' "$WORK/serve-18132.log" | head -2)"
  grep -q 'the help articles could not be read' "$WORK/serve-18132.log" && fail "$(grep 'could not be read' "$WORK/serve-18132.log")"
  grep -q 'the help articles are read' "$WORK/serve-18132.log" && { say "passed"; exit 0; }
  sleep 1
done
fail "the articles were not read in fifteen minutes"
