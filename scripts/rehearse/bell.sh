#!/usr/bin/env bash
# A busy bell over two servers on a real SurrealDB (spec 032's lesson): thirty
# people listening on one server, one of them a tab that reads nothing, while
# two hundred notifications are raised through both. Every raise is answered,
# every listener who reads is told of every one, and the server holds one live
# query for all of them.
#
# Found: a live query per listener made every notification thirty messages on
# the connection every request shares, and SurrealDB closed it under a burst;
# other people's writes failed with "Connection reset".
source "$(dirname "$0")/common.sh"

start_database
say "thirty listening, two hundred notifications, two servers"
(cd "$ROOT" && XLARGE_REHEARSAL_DB="$DB" cargo test -q -p xlarge-platform --test it \
  -- --ignored --nocapture notify::a_busy_bell_on_a_real_database) || fail "the bell"
