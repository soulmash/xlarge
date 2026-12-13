#!/usr/bin/env bash
# A database written by the SurrealDB build before and opened by the one pinned
# now (spec 137): what a server does when its image moves, and the evidence the
# company's other products wait for before they move theirs.
#
# The old build writes a laboratory with a day's work in it, a workspace made
# the ordinary way, and a demo sandbox of every kind of business the front
# door offers, sown through the product's own actions (spec 132), to a store
# on disk, and takes the first two out; then it stops
# and the pinned build opens the same store. Every table has the rows it had,
# every index answers the rows a table scan does, the server boots on it, the
# owners sign in and read what was there, the audit chains are whole, and the
# old takeouts restore on the new build table by table as they did on the old.
# Last, the old build is pointed at the store again, and what it says is
# printed. 3.3.4 advances a 3.3.0 store's version stamp. 3.3.0 refuses a store
# only where a newer build ran a migration it does not know, and otherwise
# starts with a warning that mixed versions are not supported (its
# kvs/migration, read 2026-10-14): possible, then, and not the way back to plan
# on. That is a takeout made before the move.
#
#   just rehearse upgrade                      # 3.3.0 to the pin
#   OLD_VERSION=3.3.4 just rehearse upgrade    # the next move
#
# Not in `all`: it fetches a second build, and it answers a question asked once
# a version.
export STORAGE=surrealkv
source "$(dirname "$0")/common.sh"

NEW="$SURREAL"
OLD="${OLD_SURREAL:-$("$ROOT/scripts/surreal-pinned.sh" "${OLD_VERSION:-3.3.0}")}" || fail "the old build"
PASSWORD="a long enough password"
WORKSPACES="lab acme"

# One request to the database's HTTP endpoint, every statement checked.
# query <database> <surrealql>
query() {
  curl -s -X POST "http://127.0.0.1:$DB_PORT/sql" -u "root:$ROOT_PASS" \
    -H 'Accept: application/json' -H 'surreal-ns: yerly' -H "surreal-db: $1" \
    --data-binary "$2"
}

# Every table of a database and its rows, one line each: `table rows`.
# counts <database>
counts() {
  python3 - "http://127.0.0.1:$DB_PORT" "$ROOT_PASS" "$1" <<'PY'
import base64, json, sys, urllib.request
http, password, db = sys.argv[1:4]
def sql(text):
    request = urllib.request.Request(http + "/sql", data=text.encode(), method="POST", headers={
        "Accept": "application/json", "surreal-ns": "yerly", "surreal-db": db,
        "Authorization": "Basic " + base64.b64encode(f"root:{password}".encode()).decode()})
    answers = json.load(urllib.request.urlopen(request))
    for answer in answers:
        if answer.get("status") != "OK":
            raise SystemExit(f"{db}: {text[:100]}: {answer.get('result')}")
    return [answer["result"] for answer in answers]
tables = sorted(sql("INFO FOR DB;")[0]["tables"])
if tables:
    found = sql("".join(f"SELECT count() FROM `{t}` WITH NOINDEX GROUP ALL;" for t in tables))
    for table, rows in zip(tables, found):
        print(table, rows[0]["count"] if rows else 0)
PY
}

# Every index of a database against a table scan (scripts/rehearse/index-check.py
# says how, and why a lookup goes in as a plain parameter).
# indexes <database>
indexes() {
  python3 "$ROOT/scripts/rehearse/index-check.py" "http://127.0.0.1:$DB_PORT" root "$ROOT_PASS" yerly "$1"
}

# The process started last: a server, then the database under it.
stop_last() {
  local pid="${PIDS[${#PIDS[@]}-1]}"
  kill "$pid" 2>/dev/null
  wait "$pid" 2>/dev/null
  unset 'PIDS[${#PIDS[@]}-1]'
}

build

say "the old build writes"
SURREAL="$OLD" start_database
# Every kind of business, as the demo's front door makes one: the indexes
# compared below then hold rows of every module a café, a shop or a workshop
# writes to, decimals among them.
# Behind a proxy this rehearsal plays, so each kind comes from an address of
# its own: the door gives one caller three sandboxes an hour.
"$BIN" --db "$DB" serve --domain lab.test --sandboxes 20 --demo-minutes 240 \
  --demo-extended-minutes 240 --client-address-header X-Forwarded-For --trusted-proxy 127.0.0.1 \
  --port 18703 >"$WORK/serve-demo.log" 2>&1 &
PIDS+=($!)
wait_until_serving 18703 "$WORK/serve-demo.log"
SANDBOXES=""
caller=0
for kind in laboratory general cafe restaurant retail services workshop manufacturing; do
  caller=$((caller + 1))
  made=$(curl -s -X POST http://127.0.0.1:18703/api/v1/demo -H 'host: lab.test' \
    -H "x-forwarded-for: 192.0.2.$caller" \
    -H 'content-type: application/json' -d "{\"kind\":\"$kind\",\"language\":\"en\"}")
  host=$(echo "$made" | field host 2>/dev/null)
  [ -n "$host" ] || fail "a $kind sandbox: $made"
  database="t_$(echo "${host%.lab.test}" | tr - _)"
  SANDBOXES="$SANDBOXES $database"
done
# Stopped before anything is counted: its jobs write to every workspace it
# serves.
stop_last
for database in $SANDBOXES; do
  counts "$database" >"$WORK/$database.before" || fail "counting $database"
done
echo "sandboxes:$SANDBOXES, $(cat "$WORK"/t_*.before | awk '{ s += $2 } END { print s }') rows in all the workspaces"
xl admin demo-workspace --kind laboratory --tenant lab --owner owner@example.com >/dev/null || fail "the laboratory"
xl admin user password --tenant lab --email owner@example.com --password "$PASSWORD" >/dev/null ||
  fail "the laboratory's owner's password"
workspace acme
xl admin user invite --tenant acme --email colleague@example.com >/dev/null || fail "invite"
for tenant in $WORKSPACES; do
  xl admin tenant export --tenant "$tenant" --out "$WORK/$tenant.xlarge" >/dev/null || fail "export $tenant"
  counts "t_$tenant" >"$WORK/$tenant.before" || fail "counting $tenant"
  # The same takeout restored on the old build: what the new one must match.
  xl admin tenant import --tenant "${tenant}_back" --file "$WORK/$tenant.xlarge" >/dev/null ||
    fail "the old build restoring $tenant"
  counts "t_${tenant}_back" >"$WORK/$tenant.back-before" || fail "counting ${tenant}_back"
  echo "$tenant: $(wc -l <"$WORK/$tenant.before" | tr -d ' ') tables, $(awk '{ s += $2 } END { print s }' "$WORK/$tenant.before") rows"
done
counts platform >"$WORK/platform.before" || fail "counting the platform"
indexes t_lab >"$WORK/lab.indexes-before" || { cat "$WORK/lab.indexes-before"; fail "the old build's own indexes disagree"; }
head -1 "$WORK/lab.indexes-before"
SURREAL="$OLD" stop_last

say "the new build opens the same store"
start_database
grep -i "version advanced" "$WORK/database.log" | sed 's/\x1b\[[0-9;]*m//g' | sed 's/^.*\(Datastore\)/\1/' | head -1
for tenant in $WORKSPACES; do
  counts "t_$tenant" >"$WORK/$tenant.after" || fail "counting $tenant"
  diff "$WORK/$tenant.before" "$WORK/$tenant.after" || fail "$tenant's rows changed when the new build opened them"
done
for database in $SANDBOXES; do
  counts "$database" >"$WORK/$database.after" || fail "counting $database"
  diff "$WORK/$database.before" "$WORK/$database.after" || fail "$database's rows changed"
done
counts platform >"$WORK/platform.after" || fail "counting the platform"
diff "$WORK/platform.before" "$WORK/platform.after" || fail "the platform's rows changed"
echo "every table has the rows it had"

say "every index against a table scan"
for database in platform t_lab t_acme t_lab_back t_acme_back $SANDBOXES; do
  indexes "$database" | tee "$WORK/$database.indexes" | sed -n '1p;/WRONG/p'
  [ "${PIPESTATUS[0]}" = 0 ] || fail "an index of $database disagrees with its table"
done

# Most tables of one workspace are empty, so what counts is every index with
# rows in some workspace.
echo "in all: $(cat "$WORK"/*.indexes | grep '^  checked' | sort -u | wc -l | tr -d ' ') of the $(cat "$WORK"/*.indexes | grep '^  defined' | sort -u | wc -l | tr -d ' ') indexes defined had rows somewhere and agreed with a table scan"

say "the server boots on it, and the owners read what was there"
serve lab 18701
serve acme 18702
token=$(sign_in 18701)
[ -n "$token" ] || fail "the laboratory's owner could not sign in"
samples=$(action 18701 "$token" lab_samples.list '{}' | python3 -c 'import json,sys; print(len(json.load(sys.stdin).get("rows", [])))')
[ "${samples:-0}" -gt 0 ] || fail "the laboratory's samples did not come back: $samples"
echo "the laboratory's owner signed in and read $samples samples"
token=$(sign_in 18702)
[ -n "$token" ] || fail "acme's owner could not sign in"
for tenant in $WORKSPACES; do
  xl admin audit --tenant "$tenant" >"$WORK/$tenant.audit" || { cat "$WORK/$tenant.audit"; fail "$tenant's audit chain"; }
  tail -1 "$WORK/$tenant.audit"
done

say "a takeout from the old build, restored on the new"
for tenant in $WORKSPACES; do
  xl admin tenant import --tenant "${tenant}_again" --file "$WORK/$tenant.xlarge" >/dev/null ||
    fail "the new build restoring $tenant's old takeout"
  counts "t_${tenant}_again" >"$WORK/$tenant.back-after" || fail "counting ${tenant}_again"
  diff "$WORK/$tenant.back-before" "$WORK/$tenant.back-after" ||
    fail "$tenant's old takeout restored differently on the new build"
  indexes "t_${tenant}_again" | sed -n '1p;/WRONG/p'
  [ "${PIPESTATUS[0]}" = 0 ] || fail "an index of ${tenant}_again disagrees with its table"
  echo "$tenant: the same $(wc -l <"$WORK/$tenant.back-after" | tr -d ' ') tables and rows as on the old build"
done

say "the old build, pointed at the store again"
# The two servers first, then what the new build leaves, then the database.
stop_last
stop_last
counts t_lab >"$WORK/lab.last" || fail "counting lab last"
stop_last
"$OLD" start --user root --pass "$ROOT_PASS" --bind "127.0.0.1:$DB_PORT" "surrealkv://$WORK/db" \
  --allow-origin "$ALLOW_ORIGIN" >"$WORK/database-again.log" 2>&1 &
PIDS+=($!)
opened=no
for _ in $(seq 1 $STARTING); do
  "$OLD" is-ready --endpoint "http://127.0.0.1:$DB_PORT" >/dev/null 2>&1 && { opened=yes; break; }
  kill -0 "${PIDS[${#PIDS[@]}-1]}" 2>/dev/null || break
  sleep 0.2
done
if [ "$opened" = yes ]; then
  echo "the old build opened the store the new one had advanced, saying:"
  sed 's/\x1b\[[0-9;]*m//g' "$WORK/database-again.log" | grep -iE "newer version|not supported" |
    sed 's/^.*\(This datastore\)/  \1/' | head -1 | cut -c1-200
  counts t_lab >"$WORK/lab.again" || fail "counting lab on the old build again"
  if diff "$WORK/lab.last" "$WORK/lab.again" >/dev/null; then
    echo "  and it reads the laboratory's $(awk '{ s += $2 } END { print s }' "$WORK/lab.again") rows as the new build left them"
  else
    echo "  and it reads the laboratory's rows differently from the new build:"
    diff "$WORK/lab.last" "$WORK/lab.again" | head -5
  fi
else
  echo "the old build refuses it: $(sed 's/\x1b\[[0-9;]*m//g' "$WORK/database-again.log" | grep -iE "error|version" | tail -1 | cut -c1-240)"
fi

say "passed"
echo "old: $("$OLD" version | head -1) · new: $("$NEW" version | head -1)"
