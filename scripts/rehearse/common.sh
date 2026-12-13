#!/usr/bin/env bash
# What every rehearsal needs: a real SurrealDB server, the real binary, a place
# for its files, and everything stopped again when the rehearsal ends, however
# it ends.
#
# A rehearsal is not a test. It runs the product the way it is deployed, over a
# network protocol, with authentication on and with more than one request at a
# time, which is where the defects the in-memory tests cannot see live: a driver
# session that is not ready yet, a live query that outlives its listener.

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
TARGET="${CARGO_TARGET_DIR:-$(cd "$ROOT" && cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')}"
# What the rehearsal runs on, and what it says it ran on. The phase-2 audit
# found two measurement tables in spec 003 describing this harness as
# "a real SurrealDB 3.2.4 in a release build" when every rehearsal here builds
# debug and starts the database in memory — numbers from a machine nobody
# deploys, written down as if they came from one that is deployed.
#
#   STORAGE=surrealkv PROFILE=release just rehearse how-heavy
#
# measures what a deployed machine does. The defaults stay debug and in memory
# because most rehearsals ask whether the product behaves, not what it costs,
# and a release build of this workspace is minutes. `say_database` prints both,
# so a number copied out of a rehearsal carries the mode it was measured in.
STORAGE="${STORAGE:-memory}"
PROFILE="${PROFILE:-debug}"
BIN="${XLARGE_BIN:-$TARGET/$PROFILE/xlarge-server}"
# Spelled out rather than with `-t`, because the two `mktemp`s disagree about
# what `-t` means: on a Mac it is a prefix, on Linux a template that has to end
# in X's. `-t xlarge-rehearsal` works here and fails there, leaving WORK empty
# and `rm -rf "$WORK"` pointed at nothing in particular.
WORK="$(mktemp -d "${TMPDIR:-/tmp}/xlarge-rehearsal.XXXXXXXX")"
DB_PORT="${DB_PORT:-18000}"
# The database program a rehearsal runs against. `just rehearse` sets it to the
# server pinned in docs/upstream.toml (`just surreal-get`, spec 137), and a
# script run by hand falls back to `surreal` on the PATH;
# `SURREAL=/path/to/surreal just rehearse …` runs the same rehearsal against
# another build. Every rehearsal says which one it used, because one that
# does not say proves something about nothing in particular.
SURREAL="${SURREAL:-surreal}"
DB="ws://127.0.0.1:$DB_PORT"
# Drawn for each run, never written in this file. A database on 127.0.0.1 is
# not out of a web page's reach: any page open in a browser on this machine can
# open ws://127.0.0.1:<port>/rpc, SurrealDB does not check where a WebSocket
# comes from, and a password printed in a public repository signs it in
# (the house rule for SurrealDB, 2026-10-15).
ROOT_PASS="$(openssl rand -hex 24)"
# The only origin a page may read the database's HTTP answers from: its own
# address, where no page is served. Nothing here talks to the database from a
# browser; the server reaches it from Rust, which sends no origin at all.
# `--allow-origin` takes several values, so it goes after the store, or it
# swallows the store's path and the database does not start (measured on
# SurrealDB 3.3.4).
ALLOW_ORIGIN="http://127.0.0.1:$DB_PORT"
PIDS=()

export XLARGE_DB_USER=root XLARGE_DB_PASS="$ROOT_PASS" XLARGE_FILES="$WORK/files"
# A rehearsal is a walk over the real HTTP door, and every request comes from
# this machine's one address: the door's guard (xlarge spec 169) would refuse
# it partway through. `testing` is a debug build's alone; a release rehearsal
# refuses it, so only a debug rehearsal turns it on.
if [ "$PROFILE" = debug ]; then export XLARGE_GUARD=testing; fi

stop_everything() {
  local status=${1:-$?}
  # Same reason as `build`: an empty PIDS is "unbound" on bash 3.2, and a
  # rehearsal that fails before it starts anything would die in its own trap.
  for pid in ${PIDS[@]+"${PIDS[@]}"}; do kill "$pid" 2>/dev/null; done
  wait 2>/dev/null
  # A rehearsal that failed keeps what its database, its servers and its
  # command line wrote, when `just rehearse` names a place for them: the run
  # that failed is the one that explains it, and the next may pass (`group`
  # failed once on SurrealDB 3.3.4 and passed twice after, and its message
  # went with this folder).
  if [ "$status" != 0 ] && [ -n "${REHEARSAL_LOGS:-}" ]; then
    mkdir -p "$REHEARSAL_LOGS"
    find "$WORK" -type f -name '*.log' -exec cp {} "$REHEARSAL_LOGS/" \; 2>/dev/null
  fi
  rm -rf "$WORK"
}
trap stop_everything EXIT

say() { printf '\n== %s\n' "$*"; }
fail() { printf 'REHEARSAL FAILED: %s\n' "$*" >&2; exit 1; }

# Log lines go to stderr with colour; a rehearsal shows only what was printed.
xl() { "$BIN" --db "$DB" "$@" 2>>"$WORK/cli.log"; }

build() {
  # Spelled out twice rather than built in an array: this script runs under
  # `set -u`, and macOS's bash 3.2 calls an empty array unbound. The build
  # waits its turn in the machine's queue, as every recipe's does: a rehearsal
  # that compiled beside another project's build was one more on a machine
  # that wants one at a time.
  if [ "$PROFILE" = release ]; then
    (cd "$ROOT" && env $(just _build-wait) cargo build -q --release --bin xlarge-server) || fail "the binary did not build"
  else
    (cd "$ROOT" && env $(just _build-wait) cargo build -q --bin xlarge-server) || fail "the binary did not build"
  fi
}

start_database() {
  # Nothing else may be on that port. A rehearsal whose own database fails to
  # bind attaches to the stranger that is already there instead: one left
  # behind by a run that died takes the next run's workspaces, which then
  # reports numbers about somebody else's data and fails on a name that is
  # "already" taken. Half an hour was spent on exactly that.
  if curl -sf "http://127.0.0.1:$DB_PORT/health" >/dev/null 2>&1; then
    fail "something is already answering on $DB_PORT — a database left behind by an earlier run? Stop it, or set DB_PORT"
  fi
  # `memory`, or a store on disk under this rehearsal's own directory, which is
  # thrown away with it.
  local store="$STORAGE"
  [ "$store" = surrealkv ] && store="surrealkv://$WORK/db"
  "$SURREAL" start --user root --pass "$ROOT_PASS" --bind "127.0.0.1:$DB_PORT" "$store" \
    --allow-origin "$ALLOW_ORIGIN" >"$WORK/database.log" 2>&1 &
  PIDS+=($!)
  for _ in $(seq 1 $STARTING); do
    "$SURREAL" is-ready --endpoint "http://127.0.0.1:$DB_PORT" >/dev/null 2>&1 && { say_database; return; }
    kill -0 "${PIDS[${#PIDS[@]}-1]}" 2>/dev/null ||
      fail "SurrealDB stopped as it started; is port $DB_PORT free? $(tail -3 "$WORK/database.log")"
    sleep 0.2
  done
  fail "SurrealDB did not start in two minutes: $(tail -3 "$WORK/database.log")"
}

# How long anything a rehearsal starts is given to answer: two minutes, in
# fifths of a second, and not a moment longer than it takes. The first boot on
# an empty surrealkv store passed twenty seconds on a loaded Mac (`group`,
# 2026-10-15, and yerly's rehearsals the same), and a shorter limit fails a
# rehearsal for the machine's load rather than for anything in the product.
STARTING=600

# Waits for the server started last to answer /health. One that has stopped is
# not waited for.
# wait_until_serving <port> <its log>
wait_until_serving() {
  local port=$1 log=$2 pid=${PIDS[${#PIDS[@]}-1]}
  for _ in $(seq 1 $STARTING); do
    curl -sf "http://127.0.0.1:$port/health" >/dev/null && return
    kill -0 "$pid" 2>/dev/null || fail "the server on $port stopped as it started: $(tail -3 "$log")"
    sleep 0.2
  done
  fail "the server on $port did not start in two minutes: $(tail -3 "$log")"
}

# What this rehearsal is proving things against. Printed by `start_database`, so
# every rehearsal's output names the build.
say_database() {
  printf 'database: %s · %s · %s build\n' \
    "$("$SURREAL" version 2>/dev/null | head -1)" "$STORAGE" "$PROFILE"
}

# serve <tenant> <port> [more flags]
serve() {
  local tenant=$1 port=$2
  shift 2
  "$BIN" --db "$DB" serve --tenant "$tenant" --port "$port" "$@" >"$WORK/serve-$port.log" 2>&1 &
  PIDS+=($!)
  wait_until_serving "$port" "$WORK/serve-$port.log"
}

# action <port> <token or ""> <action> <context json>
action() {
  curl -s -X POST "http://127.0.0.1:$1/api/v1/action" -H 'content-type: application/json' \
    ${2:+-H "authorization: Bearer $2"} \
    -d "{\"surfaceId\":\"\",\"action\":\"$3\",\"context\":$4}"
}

# Like `action`, but prints the body on one line and the HTTP status on the
# next. A rehearsal that only sees the body cannot tell a refusal from an
# answer that happens to have a `code` field of its own — a lot's code, say.
# call <port> <token or ""> <action> <context json>
call() {
  curl -s -w '\n%{http_code}' -X POST "http://127.0.0.1:$1/api/v1/action" \
    -H 'content-type: application/json' \
    ${2:+-H "authorization: Bearer $2"} \
    -d "{\"surfaceId\":\"\",\"action\":\"$3\",\"context\":$4}"
}

# One statement against a workspace's own database, answered as JSON.
#
# Two things this exists for, both of which cost a rehearsal an hour.
#
# `surreal sql` reads its statements from standard input and opens an
# interactive shell when there are none, which on a Mac ends in `Abort trap: 6`
# rather than an error anybody can read.
#
# And it reads **one statement per line**. A query written across three lines
# for readability is three statements, two of which are fragments: the answer
# comes back a different shape, a helper that falls back to "0" reports an empty
# warehouse, and every assertion about an empty warehouse passes. So the
# newlines are folded out here rather than remembered at each call.
# sql <statement> [tenant]
sql() {
  printf '%s\n' "$(printf '%s' "$1" | tr '\n' ' ')" |
    "$SURREAL" sql --endpoint "$DB" --user root --pass "$ROOT_PASS" \
      --ns yerly --db "t_${2:-acme}" --json 2>/dev/null
}

# The one number a JSON answer carries, or UNREADABLE.
#
# Never a fallback: a reader that answers 0 when it could not read passes every
# assertion about an empty warehouse, which is most of them.
# one_number <field>
one_number() {
  python3 -c '
import json, sys
field = sys.argv[1]
try:
    found = json.load(sys.stdin)
except ValueError:
    print("UNREADABLE")
    raise SystemExit
while isinstance(found, list):
    if not found:
        # No rows at all is a real zero: nothing has been written yet.
        print("0")
        raise SystemExit
    found = found[0]
print(found[field] if isinstance(found, dict) and field in found else "UNREADABLE")' "$1"
}

field() { python3 -c "import json,sys; print(json.load(sys.stdin).get('$1', ''))"; }

# a workspace with an owner who has a password
workspace() {
  local tenant=$1
  xl admin tenant create --tenant "$tenant" --name "$tenant" --owner owner@example.com >/dev/null ||
    fail "tenant create"
  xl admin user password --tenant "$tenant" --email owner@example.com --password "a long enough password" >/dev/null ||
    fail "user password"
}

sign_in() {
  action "$1" "" auth.sign_in '{"email":"owner@example.com","password":"a long enough password"}' | field token
}

# the number of live queries the database holds on one table of one workspace
live_queries() {
  echo "INFO FOR TABLE $2;" |
    "$SURREAL" sql --endpoint "$DB" --user root --pass "$ROOT_PASS" --ns yerly --db "t_$1" --json 2>/dev/null |
    python3 -c '
import json, sys
for line in sys.stdin:
    try:
        found = json.loads(line)
    except ValueError:
        continue
    def lives(value):
        if isinstance(value, dict):
            if "lives" in value:
                return value["lives"]
            value = list(value.values())
        if isinstance(value, list):
            for item in value:
                result = lives(item)
                if result is not None:
                    return result
    result = lives(found)
    if result is not None:
        print(len(result))
        break
'
}
