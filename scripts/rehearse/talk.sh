#!/usr/bin/env bash
# Eight people writing the first message on a record, and in their own
# conversation, at the same moment on a real SurrealDB (spec 077, the
# write-skew rule): five rounds, one conversation each, every message kept.
# The guard is the record itself: a conversation's id is worked out from what
# it is about.
source "$(dirname "$0")/common.sh"

start_database
say "eight people, first messages at once, five rounds"
(cd "$ROOT" && XLARGE_REHEARSAL_DB="$DB" cargo test -q -p xlarge-platform --test it \
  -- --ignored --nocapture talk::eight_first_messages_at_once_on_a_real_database) || fail "people talking"
