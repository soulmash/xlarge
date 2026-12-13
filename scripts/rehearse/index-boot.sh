#!/usr/bin/env bash
# What a boot costs a large workspace when a schema file has changed, and that
# it rebuilds only the indexes that need it (spec 139).
#
# A workspace of BOOT_ROWS ledger entries and as many mails boots:
#
#   1. with nothing to apply, the floor every other boot is held to;
#   2. with accounting's and identity's files marked changed and every index
#      in them already built: under SurrealDB 3.3.4 an `OVERWRITE` rebuilt
#      them all (49.5 s against 2.8 s, spec 138), and now none is sent;
#   3. with one ordinary index taken away: the server answers while it builds
#      in the background, the ledger is right meanwhile, and the index ends
#      `ready` with its fingerprint written;
#   4. with that index's build stopped half way, the database stopped with a
#      minute's grace (rule 15, never a kill): the next boot builds it again;
#   5. with a fingerprint row taken away: a rebuild, never a skip;
#   6. with a UNIQUE index in `error` over a duplicate (built CONCURRENTLY by
#      hand, the way 3.3.4 lets a duplicate in): the boot says so at error
#      level and fails; with the duplicate gone, the next boot rebuilds it
#      before it answers;
#   7. with a UNIQUE index taken away over a duplicate: the boot fails, as
#      it always has.
#
#   just rehearse index-boot
#   STORAGE=surrealkv just rehearse index-boot     # the engine a box runs
#
# Not in `all`: it seeds a large workspace.
source "$(dirname "$0")/common.sh"
BOOT_ROWS=${BOOT_ROWS:-100000}
# A changed file with its indexes in place costs at most this many times a
# boot with nothing to apply, and a few seconds besides.
CEILING=${CEILING:-3}
ORDINARY=journal_entry_reverses
# On the mail, whose rows may be deleted: the ledger refuses to delete an
# entry, so a duplicate entry could never be taken away again.
UNIQUE=mail_once
build
start_database
workspace acme

ME=$(sql "SELECT VALUE record::id(id) FROM app_user WHERE email = 'owner@example.com';" |
  python3 -c 'import json,sys; v=json.load(sys.stdin)
while isinstance(v, list): v = v[0]
print(v)')
[ -n "$ME" ] || fail "no owner"

say "a workspace of $BOOT_ROWS entries and as many mails"
sql "CREATE account:ib1 SET code = '999.IB1', name = 'Rehearsal one', kind = 'asset';
     CREATE account:ib2 SET code = '999.IB2', name = 'Rehearsal two', kind = 'income';" >/dev/null
# Ten thousand a statement: one FOR over a hundred thousand is one transaction,
# and the memory engine was still writing it after an hour (2026-10-15).
for ((from = 1; from <= BOOT_ROWS; from += 10000)); do
  to=$((from + 9999 < BOOT_ROWS ? from + 9999 : BOOT_ROWS))
  sql "FOR \$n IN $from..=$to {
         CREATE type::record('journal_entry', 'b' + <string> (10000000 + \$n))
           SET number = 'IB-' + <string> \$n, day = '2026-10-01', period = '2026-10',
               description = 'filler', source = 'manual', created_by = '$ME',
               lines = [{ account: account:ib1, debit: 1dec, credit: 0dec },
                        { account: account:ib2, debit: 0dec, credit: 1dec }];
         CREATE mail SET kind = 'rehearsal', about = 'report_run:' + <string> \$n,
           once = crypto::sha256(<string> \$n), subject = 'filler', body = 'filler', state = 'sent';
       };" >/dev/null || fail "seeding"
done
entries=$(sql "SELECT count() FROM journal_entry GROUP ALL;" | one_number count)
[ "$entries" -ge "$BOOT_ROWS" ] || fail "the workspace holds $entries entries, not $BOOT_ROWS"

# status <index> <table>: the build's state as SurrealDB says it, or `none`.
status() {
  sql "INFO FOR INDEX $1 ON $2;" | python3 -c 'import json,sys
v=json.load(sys.stdin)
while isinstance(v, list): v = v[0] if v else {}
print(((v or {}).get("building") or {}).get("status") or "none")'
}
# until_ready <index> <table>: waits two minutes at most.
until_ready() {
  for _ in $(seq 1 $STARTING); do
    [ "$(status "$1" "$2")" = ready ] && return
    sleep 0.2
  done
  fail "$1 is not ready two minutes after the boot: $(status "$1" "$2")"
}
changed() {
  sql "UPDATE _schema_version:identity, _schema_version:accounting SET fingerprint = 'changed';" \
    >/dev/null || fail "marking the files changed"
}
stop_last() {
  local pid="${PIDS[${#PIDS[@]}-1]}"
  kill "$pid" 2>/dev/null
  wait "$pid" 2>/dev/null
  unset 'PIDS[${#PIDS[@]}-1]'
}
# The database is the first thing started. SIGTERM, and a minute to close
# (rule 15): surrealkv 0.21.4 can lose a confirmed commit to a kill.
stop_database() {
  local pid="${PIDS[0]}"
  kill -TERM "$pid" 2>/dev/null
  for _ in $(seq 1 300); do kill -0 "$pid" 2>/dev/null || break; sleep 0.2; done
  kill -0 "$pid" 2>/dev/null && fail "the database did not close in a minute"
  PIDS=("${PIDS[@]:1}")
}
# boot <port>: from starting the server to its answering (SERVE_MS) and to its
# first page of the ledger (BOOT_MS). Not in a `$(…)`: the server it starts
# belongs to this shell's PIDS.
boot() {
  local started
  started=$(python3 -c 'import time; print(time.time())')
  serve acme "$1"
  SERVE_MS=$(python3 -c "import time; print(round((time.time() - $started) * 1000))")
  TOKEN=$(sign_in "$1")
  LEDGER=$(call "$1" "$TOKEN" accounting.entries '{}')
  printf '%s' "$LEDGER" | tail -1 | grep -q '^200$' || fail "the ledger after a boot"
  BOOT_MS=$(python3 -c "import time; print(round((time.time() - $started) * 1000))")
}
# boot_fails <port>: a boot that must refuse. It fails the rehearsal if the
# server answers, and waits two minutes at most for it to stop.
boot_fails() {
  local port=$1 pid
  "$BIN" --db "$DB" serve --tenant acme --port "$port" >"$WORK/serve-$port.log" 2>&1 &
  pid=$!
  for _ in $(seq 1 $STARTING); do
    if ! kill -0 "$pid" 2>/dev/null; then
      wait "$pid" && fail "the boot on $port stopped saying all was well"
      return 0
    fi
    if curl -sf "http://127.0.0.1:$port/health" >/dev/null; then
      kill "$pid"; wait "$pid" 2>/dev/null
      fail "the boot on $port answered"
    fi
    sleep 0.2
  done
  kill "$pid"; wait "$pid" 2>/dev/null
  fail "the boot on $port neither answered nor stopped in two minutes"
}
under_ceiling() { # under_ceiling <ms> <what>
  [ "$1" -le $((PLAIN * CEILING + 5000)) ] ||
    fail "$2 took $1 ms against $PLAIN ms with nothing to apply"
}

say "1. nothing to apply"
boot 18531
PLAIN=$BOOT_MS
stop_last
printf '  %s ms\n' "$PLAIN"

say "2. both files changed, every index already built"
changed
boot 18532
printf '  %s ms\n' "$BOOT_MS"
under_ceiling "$BOOT_MS" "a boot that sent its indexes again"
grep 'schema applied' "$WORK/serve-18532.log" | grep -q accounting ||
  fail "the boot did not apply accounting's file again"
grep -qE "index (built|building)" "$WORK/serve-18532.log" &&
  fail "a boot with every index in place built one: $(grep -E 'index (built|building)' "$WORK/serve-18532.log" | head -3)"
stop_last

say "3. ordinary indexes taken away: built behind the server"
# Three, so the builds outlast the boot and the ledger can be read during
# them; the ledger's page looks up "which entry reverses this one" through
# the first.
sql "REMOVE INDEX $ORDINARY ON journal_entry;
     REMOVE INDEX journal_entry_account ON journal_entry;
     REMOVE INDEX journal_entry_partner ON journal_entry;" >/dev/null
changed
started=$(python3 -c 'import time; print(time.time())')
serve acme 18533
SERVE_MS=$(python3 -c "import time; print(round((time.time() - $started) * 1000))")
TOKEN=$(sign_in 18533)
# The server answers at once. A full page of the ledger meanwhile reads the
# table for each of its rows, the index it looks up through missing: the price
# spec 139 chose, slower and never wrong. Five rows are read here, so a read
# lands while the build is still going.
printf '  answering in %s ms, the index then %s\n' "$SERVE_MS" "$(status $ORDINARY journal_entry)"
under_ceiling "$SERVE_MS" "a boot with indexes to build"
# The page read while the index builds is the page read once it is built:
# the planner leaves an index alone until it is ready, and reads the table.
# A read counts as during only with the build unfinished before and after it.
pages=()
for _ in $(seq 1 $STARTING); do
  before=$(status $ORDINARY journal_entry)
  [ "$before" = ready ] && break
  [ "$before" = error ] && fail "$ORDINARY ended in error: $(sql "INFO FOR INDEX $ORDINARY ON journal_entry;")"
  page=$(call 18533 "$TOKEN" accounting.entries '{"limit":5}')
  case "$(status $ORDINARY journal_entry)" in started|indexing) pages+=("$page") ;; esac
done
[ "${#pages[@]}" -gt 0 ] ||
  fail "the build ended before the ledger could be read during it; nothing was compared"
after=$(call 18533 "$TOKEN" accounting.entries '{"limit":5}')
for page in "${pages[@]}"; do
  [ "$page" = "$after" ] || fail "the ledger's page while its index built is not its page after"
done
printf '  %s reads of the ledger during the build, each the page it reads after\n' "${#pages[@]}"
for index in journal_entry_account journal_entry_partner; do until_ready $index journal_entry; done
stop_last

say "4. that build stopped half way, with the database"
sql "REMOVE INDEX $ORDINARY ON journal_entry;" >/dev/null
changed
serve acme 18534
seen=""
for _ in $(seq 1 $STARTING); do
  seen=$(status $ORDINARY journal_entry)
  [ "$seen" = started ] || [ "$seen" = indexing ] && break
  [ "$seen" = ready ] && break
  sleep 0.05
done
printf '  stopped at %s\n' "$seen"
stop_last
stop_database
start_database
boot 18535
until_ready $ORDINARY journal_entry
stop_last

say "5. a fingerprint row taken away"
sql "DELETE _index_fingerprint:['journal_entry', '$ORDINARY'];" >/dev/null
[ "$(sql "SELECT count() FROM _index_fingerprint:['journal_entry', '$ORDINARY'] GROUP ALL;" | one_number count)" = 0 ] ||
  fail "the fingerprint row is still there"
changed
boot 18536
until_ready $ORDINARY journal_entry
# Said behind the server, once the build is under way and once it is done.
for _ in $(seq 1 $STARTING); do
  grep 'index built' "$WORK/serve-18536.log" | grep -q "$ORDINARY" && break
  sleep 0.2
done
grep 'index built' "$WORK/serve-18536.log" | grep -q "$ORDINARY" ||
  fail "a boot with no fingerprint for $ORDINARY did not build it again"
stop_last

say "6. a UNIQUE index in error over a duplicate"
sql "DEFINE INDEX OVERWRITE $UNIQUE ON mail FIELDS once UNIQUE CONCURRENTLY;
     CREATE mail:ibdup SET kind = 'rehearsal', about = 'report_run:dup',
       once = crypto::sha256('1'), subject = 'the duplicate', body = 'filler', state = 'sent';" >/dev/null
for _ in $(seq 1 $STARTING); do
  [ "$(status $UNIQUE mail)" = error ] && break
  sleep 0.2
done
[ "$(status $UNIQUE mail)" = error ] ||
  fail "3.3.4 did not leave $UNIQUE in error over a duplicate: $(status $UNIQUE mail)"
changed
boot_fails 18537
grep -E 'ERROR' "$WORK/serve-18537.log" | grep -q "$UNIQUE" ||
  fail "the boot did not name $UNIQUE at error level: $(tail -3 "$WORK/serve-18537.log")"
sql "DELETE mail:ibdup;" >/dev/null
[ "$(sql "SELECT count() FROM mail:ibdup GROUP ALL;" | one_number count)" = 0 ] ||
  fail "the duplicate is still there"
boot 18538
[ "$(status $UNIQUE mail)" = ready ] ||
  fail "$UNIQUE is $(status $UNIQUE mail) once the server answers, not ready"
stop_last

say "7. a UNIQUE index taken away over a duplicate"
sql "REMOVE INDEX $UNIQUE ON mail;
     CREATE mail:ibdup SET kind = 'rehearsal', about = 'report_run:dup',
       once = crypto::sha256('1'), subject = 'the duplicate', body = 'filler', state = 'sent';" >/dev/null
changed
boot_fails 18539
grep -q "$UNIQUE" "$WORK/serve-18539.log" ||
  fail "the failed boot did not name $UNIQUE: $(tail -3 "$WORK/serve-18539.log")"

say "passed"
