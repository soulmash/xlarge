#!/usr/bin/env bash
# Does a database per workspace scale? The four measurements spec 003 names,
# taken at 5, 50 and 200 workspaces.
#
# The whole architecture rests on one sentence of SurrealDB's own documentation
# and on nobody's public benchmark. Atlassian's account of three million tables
# says where a design like this gives way: schema work that touches every
# workspace, the memory of a process that has opened them all, taking one out
# and putting it back while the others are there, and how long a restart takes.
#
# On disk (`surrealkv`), not in memory, because a restart of an in-memory
# database measures nothing. Run one size:
#
#   WORKSPACES=50 just rehearse how-many
#
# and read the printed table. It asserts only that nothing collapses; the point
# is the numbers, which go into spec 003 (a private design note) with the date and the machine.
#
# **How the short ones are timed.** The first version of this put a `python3 -c`
# at each end of every interval — about sixty milliseconds of interpreter
# start-up inside a ninety millisecond measurement — and timed "how long until
# the database answers" by starting the `surreal` command-line program, which
# measured that program's own start thirty times over. So: the clock lives
# inside the process that runs the thing (`timed_ms`), a question is asked over
# HTTP with curl reporting its own round trip, and what the database itself says
# the question cost is printed beside it.
source "$(dirname "$0")/common.sh"

WORKSPACES=${WORKSPACES:-5}
# Generous on purpose: this catches a collapse, not a slow machine.
CEILING_S=${CEILING_S:-600}
HTTP="http://127.0.0.1:$DB_PORT"

# How long a command takes, in milliseconds, timed by the process that runs it.
# The number is printed whether the command succeeded or not; the exit status is
# the command's, so a caller can still fail on it.
timed_ms() {
  # What the command prints goes to the log, not into the number: the only
  # thing on standard output here is the milliseconds.
  perl -MTime::HiRes=time -e '
    open(my $mine, ">&", \*STDOUT) or die $!;
    open(STDOUT, ">&", \*STDERR) or die $!;
    my $started = time;
    my $rc = system(@ARGV);
    printf {$mine} "%d\n", (time - $started) * 1000;
    exit($rc == 0 ? 0 : 9)' -- "$@"
}

now_ms() { perl -MTime::HiRes=time -e 'printf "%d", time * 1000'; }

# A database that survives being stopped, which is what a restart means.
# Started and waited for inside one script, so the wait can be timed without a
# clock process of its own.
# Stopped however this rehearsal ends, even when it ends before the pid has
# been picked up: an orphan holding the port is what the next run attaches to.
stop_the_database() {
  [ -f "$WORK/db.pid" ] && kill "$(cat "$WORK/db.pid")" 2>/dev/null
  return 0
}
trap 'status=$?; stop_the_database; stop_everything "$status"' EXIT

cat >"$WORK/start-database.sh" <<EOF
"$SURREAL" start --user root --pass "$ROOT_PASS" --bind "127.0.0.1:$DB_PORT" \\
  "surrealkv://$WORK/db" --allow-origin "$ALLOW_ORIGIN" >>"$WORK/database.log" 2>&1 &
echo \$! >"$WORK/db.pid"
# A busy poll, so the number is not a multiple of somebody's sleep. One curl is
# about five milliseconds, and that is this measurement's resolution.
until curl -sf "$HTTP/health" >/dev/null 2>&1; do :; done
EOF

# Prints how long it took to answer /health. The caller picks the pid up from
# the file afterwards, because this runs inside `$( )` and a variable set in a
# subshell is set nowhere.
start_kept_database() {
  timed_ms bash "$WORK/start-database.sh" || fail "SurrealDB did not start on $DB_PORT"
}

kept_database_is_up() {
  DB_PID=$(cat "$WORK/db.pid")
  PIDS+=("$DB_PID")
}

# One question over HTTP, as a client asks it: the round trip in milliseconds,
# with the answer left in $WORK/answer.
asked_ms() { # asked_ms <database> <statement>
  curl -s -o "$WORK/answer" -w '%{time_total}' -X POST "$HTTP/sql" \
    -u "root:$ROOT_PASS" -H "surreal-ns: yerly" -H "surreal-db: $1" \
    -H "Accept: application/json" -d "$2" |
    awk '{printf "%d", $1 * 1000}'
}

# What the database itself says the last question cost.
database_said() {
  python3 -c '
import json, sys
try:
    answer = json.load(open(sys.argv[1]))
    print(answer[0].get("time", "?") if isinstance(answer, list) and answer else "?")
except Exception:
    print("?")' "$WORK/answer"
}

# The resident memory of a running process, in megabytes.
rss_mb() { ps -o rss= -p "$1" 2>/dev/null | awk '{printf "%.0f", $1/1024}'; }

say "$WORKSPACES workspaces, on disk"
build
if curl -sf "$HTTP/health" >/dev/null 2>&1; then
  fail "something is already answering on $DB_PORT — a database left behind by an earlier run? Stop it, or set DB_PORT"
fi
start_kept_database >/dev/null
kept_database_is_up
# This one always runs on disk — a restart of an in-memory database measures
# nothing — so it names `surrealkv` itself rather than whatever STORAGE says.
printf 'database: %s · surrealkv · %s build\n' \
  "$("$SURREAL" version 2>/dev/null | head -1)" "$PROFILE"

# ── 1. making them ────────────────────────────────────────────────────────
# Every workspace created and brought up to this build's schema: what
# onboarding a customer costs.
cat >"$WORK/make.sh" <<EOF
for n in \$(seq 1 $WORKSPACES); do
  key=\$(printf 'w%04d' "\$n")
  "$BIN" --db "$DB" admin tenant create --tenant "\$key" --name "\$key" \\
    --owner "owner@\$key.test" >/dev/null 2>>"$WORK/cli.log" || exit 1
done
EOF
made_ms=$(timed_ms bash "$WORK/make.sh") || fail "a workspace was not made; see $WORK/cli.log"
printf '%-44s %8s ms  (%s ms each)\n' "made $WORKSPACES workspaces, schema and all" "$made_ms" \
  "$(( made_ms / WORKSPACES ))"

# ── 2. one pass over every workspace ─────────────────────────────────────
# What a release does: every workspace opened and checked against this build's
# schema, in **one** process (`admin schema apply --all`), so that its own
# resident memory answers "a server that has touched all of them". Sampled
# while it runs — a sample, not a high-water mark the kernel kept, and the
# sample count is printed so that a number taken from three looks like one.
"$BIN" --db "$DB" admin schema apply --all >/dev/null 2>>"$WORK/cli.log" &
apply_pid=$!
PIDS+=("$apply_pid")
started=$(now_ms)
peak_mb=0
samples=0
while kill -0 "$apply_pid" 2>/dev/null; do
  mb=$(rss_mb "$apply_pid")
  if [ -n "$mb" ] && [ "$mb" -gt "$peak_mb" ]; then peak_mb=$mb; fi
  samples=$(( samples + 1 ))
  sleep 0.02
done
wait "$apply_pid" || fail "schema apply --all refused; see $WORK/cli.log"
pass_ms=$(( $(now_ms) - started ))
warm_mb=$(rss_mb "$DB_PID")
printf '%-44s %8s ms  (%s ms each)\n' "checked all $WORKSPACES against this build" "$pass_ms" \
  "$(( pass_ms / WORKSPACES ))"
printf '%-44s %8s MB  (after writing them all)\n' "the database, warm" "$warm_mb"
printf '%-44s %8s MB  (%s samples)\n' "one process that opened all $WORKSPACES" "$peak_mb" "$samples"

# ── 3. one workspace out and back ────────────────────────────────────────
# Taking one customer's data out and putting it back while the others are
# there: the thing a database per workspace is supposed to make easy. These
# workspaces hold their schema, an owner and their seeds and no business rows,
# so this is the floor; what a takeout of a full workspace costs is
# `how-heavy`'s to say.
export_ms=$(timed_ms "$BIN" --db "$DB" admin tenant export --tenant w0001 --out "$WORK/one.xlarge") ||
  fail "export"
import_ms=$(timed_ms "$BIN" --db "$DB" admin tenant import --tenant w0001_back --file "$WORK/one.xlarge") ||
  fail "import"
printf '%-44s %8s ms\n' "taking one workspace out" "$export_ms"
printf '%-44s %8s ms  (a new workspace and every row)\n' "putting it back beside the others" "$import_ms"

# ── 4. a restart ─────────────────────────────────────────────────────────
# Stopped and started again, then asked a question: how long a machine that
# went down is away for, which is the number an operator is asked about.
# Stopped with SIGTERM, a clean close, and asked only whether it answers: this
# proves nothing about a kill -9, after which surrealkv 0.21 can lose a commit
# it confirmed (its issue 428, the company's SurrealDB rule 16), and no
# rehearsal here kills the database that way.
kill "$DB_PID" 2>/dev/null
wait "$DB_PID" 2>/dev/null || true
ready_ms=$(start_kept_database)
kept_database_is_up
first_ms=$(asked_ms t_w0001 "SELECT VALUE count() FROM app_user GROUP ALL;")
said=$(database_said)
grep -q "[0-9]" "$WORK/answer" || fail "the restarted database answered nothing: $(cat "$WORK/answer")"
cold_mb=$(rss_mb "$DB_PID")
printf '%-44s %8s ms\n' "restart, until it answers /health" "$ready_ms"
printf '%-44s %8s ms  (the database says %s)\n' "and the first question over HTTP" "$first_ms" "$said"
printf '%-44s %8s MB  (cold, just restarted)\n' "the database, cold" "$cold_mb"

# Making the workspaces is the one step whose cost is per workspace, so its
# ceiling is too: ten seconds each, where it takes about three and a half.
# Everything else is measured once and must not move with the count at all —
# that is the whole question this rehearsal asks.
[ "$made_ms" -le $(( WORKSPACES * 10000 )) ] ||
  fail "making $WORKSPACES workspaces took ${made_ms}ms, past 10s each"
for ms in "$pass_ms" "$export_ms" "$import_ms" "$ready_ms" "$first_ms"; do
  [ "$ms" -le $(( CEILING_S * 1000 )) ] ||
    fail "something took ${ms}ms, past the ${CEILING_S}s ceiling — see the numbers above"
done

say "passed — the numbers above are the point"
