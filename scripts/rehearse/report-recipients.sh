#!/usr/bin/env bash
# Eight managers saving the same customer's first report addresses at the same
# moment on a real SurrealDB (spec 076, the write-skew rule): five rounds, one
# row for each customer, written once. The guard is the unique index on the
# customer, with the version read and written in one statement.
source "$(dirname "$0")/common.sh"

start_database
say "eight managers, one customer's first card, five rounds"
(cd "$ROOT" && XLARGE_REHEARSAL_DB="$DB" cargo test -q -p xlarge-module-lab-reports --test it \
  -- --ignored --nocapture mailing::eight_managers_saving_a_first_card_on_a_real_database) || fail "the report recipients"
