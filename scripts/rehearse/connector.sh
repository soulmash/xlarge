#!/usr/bin/env bash
# A workspace as a connector, on a store on disk (spec 036, ADR 0035): ten
# rounds of eight bringing the same code at once, then the same refresh token.
# Each is spent once — one set of tokens — and every other is told the grant is
# not valid, never a collision of the store's.
#
# On surrealkv unless told otherwise, as a server keeps its data: the
# collisions this is about are the store's, and the in-memory engine the tests
# run on draws them differently.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"

start_database
say "eight bringing one code at once, then one refresh token, ten rounds"
(cd "$ROOT" && XLARGE_REHEARSAL_DB="$DB" cargo test -q -p xlarge-platform --test connector \
  -- --ignored --nocapture spent_once_on_a_real_database) || fail "the connector's codes"
