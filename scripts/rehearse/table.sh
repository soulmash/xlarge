#!/usr/bin/env bash
# Thirty guests at one table, over two doors, on a real SurrealDB (spec 032).
#
# Every line lands once though each is sent twice, and every guest following
# the table is told of every line, whichever door it was written through. The
# guests are the door's second product's (the shop's tab), because xlarge has
# no guest of its own; the two doors are two routers with their own
# connections to the one database, in one process.
source "$(dirname "$0")/common.sh"

start_database
say "thirty guests, three lines each, over two doors"
(cd "$ROOT" && XLARGE_REHEARSAL_DB="$DB" cargo test -q -p xlarge-door --test a_second_product \
  -- --ignored --nocapture a_full_table_over_two_doors) || fail "the table"
say "thirty guests start following the table at the same moment, over two doors, five rounds"
(cd "$ROOT" && XLARGE_REHEARSAL_DB="$DB" cargo test -q -p xlarge-door --test a_second_product \
  -- --ignored --nocapture thirty_follow_at_once_over_two_doors) || fail "following at once"
