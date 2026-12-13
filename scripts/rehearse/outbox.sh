#!/usr/bin/env bash
# Eight workers draining one workspace's outbox at the same moment on a real
# SurrealDB (spec 076, the write-skew rule): twenty mails, five rounds, each
# mail handed to the mail server once. The guard is the claim: one statement
# that moves a waiting mail to sending at the version it was read at, so of
# eight workers reading the same row one moves it and the rest find nothing.
# Then the same eight under an hour of five (spec 137): the guard is the count's
# one statement on the hour's one row, and five go each round.
source "$(dirname "$0")/common.sh"

start_database
say "eight workers, twenty mails, five rounds; then under an hour of five"
(cd "$ROOT" && XLARGE_REHEARSAL_DB="$DB" cargo test -q -p xlarge-platform --test it \
  -- --ignored --nocapture outgoing::eight_workers_) || fail "the outbox"
