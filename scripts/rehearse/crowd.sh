#!/usr/bin/env bash
# A crowd at the door, on a store on disk (Yerly, 2026-10-06): forty people at
# once, ten rounds, asking for a code, signing in, getting it wrong and
# joining, while a table's guests are sent home, guests sit down at the next,
# notices go out and somebody marks theirs read. Each is answered as it should
# be, and none with a conflict.
#
# On surrealkv unless told otherwise, as a server keeps its data: the
# collisions this is about are the store's, and the in-memory engine the tests
# run on draws them differently.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"

start_database
say "forty at the door at once, ten rounds, beside a table's guests and the bell"
(cd "$ROOT" && XLARGE_REHEARSAL_DB="$DB" cargo test -q -p xlarge-platform --test it \
  -- --ignored --nocapture identity::a_crowd_at_the_door) || fail "the crowd"
