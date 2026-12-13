#!/usr/bin/env bash
# The workspace boundary, as the database keeps it rather than as the code
# remembers it.
#
# A request is answered through a user defined inside that one workspace's
# database. This rehearsal signs in as that very user — working its password
# out for itself, the way the server does — and then tries every way out of
# the workspace there is: another database in the same query stack, a sign-in
# against another database, and the statements that would let it make itself a
# way out. What it is protecting against is a defect in this product: a batch
# that carries a caller's text can carry `USE DB` with it, and the user the
# server itself signs in as is defined on the namespace, so such a batch would
# reach another workspace. `tenant_boundary.rs` scans every query body for
# exactly that, and this is the second lock: the scan can only see what is
# written today, and the database refuses whatever is written tomorrow.
#
# The password is worked out here as well as in `src/platform/src/db.rs`. That
# is the point: if the server's derivation changes and this one does not, the
# sign-in below fails and the rehearsal says so.
source "$(dirname "$0")/common.sh"

build
start_database
workspace acme
workspace globex

# What `Db::request_password` works out, in the other language.
request_password() { # request_password <database>
  python3 -c '
import hashlib, sys
password, namespace, database = sys.argv[1:4]
digest = hashlib.sha256()
digest.update(b"xlarge/request-user/v1\0")
digest.update(password.encode())
digest.update(b"\0")
digest.update(namespace.encode())
digest.update(b"\0")
digest.update(database.encode())
print(digest.hexdigest())' "$ROOT_PASS" yerly "$1"
}

# What `Db::alert_password` works out. The label is the only difference, so
# the two sessions can never sign in as each other. Same pin as the server:
# if one side changes, the sign-in below fails.
alert_password() { # alert_password <database>
  python3 -c '
import hashlib, sys
password, namespace, database = sys.argv[1:4]
digest = hashlib.sha256()
digest.update(b"xlarge/alert-reader/v1\0")
digest.update(password.encode())
digest.update(b"\0")
digest.update(namespace.encode())
digest.update(b"\0")
digest.update(database.encode())
print(digest.hexdigest())' "$ROOT_PASS" yerly "$1"
}

# One statement as the alert reader. The sql command this file uses for the
# workspace takes `--user` and `--pass`; a record access has neither, so this
# session signs in over HTTP and sends the statement with the token.
as_the_reader() { # as_the_reader <database> <statement>
  local token
  token=$(curl -sf -X POST "http://127.0.0.1:$DB_PORT/signin" \
    -H 'content-type: application/json' \
    -H 'accept: application/json' \
    -d "{\"ns\":\"yerly\",\"db\":\"$1\",\"ac\":\"alert\",\"pass\":\"$(alert_password "$1")\"}") ||
    fail "the alert reader could not sign in to $1"
  token=$(printf '%s' "$token" | tr -d '" \n')
  [ -n "$token" ] || fail "the alert reader was given an empty token for $1"
  # `-s` without `-f`: a refused write is an HTTP error and still an
  # answer. The rows, read afterwards as root, say whether it landed.
  curl -s -S -X POST "http://127.0.0.1:$DB_PORT/sql" \
    -H "authorization: Bearer $token" \
    -H 'accept: application/json' \
    -H 'surreal-ns: yerly' \
    -H "surreal-db: $1" \
    --data-binary "$2" || fail "the alert reader could not ask $1: $2"
}

# One statement as the workspace's own user, answered as JSON.
as_the_workspace() { # as_the_workspace <database> <signed in to> <statement>
  printf '%s\n' "$(printf '%s' "$3" | tr '\n' ' ')" |
    "$SURREAL" sql --endpoint "$DB" --user request --pass "$(request_password "$1")" \
      --auth-level database --ns yerly --db "$2" --json 2>&1 |
    grep -viE '^#|^$|welcome to the|multi-line query|separated by a|To exit, send|Consult https|SurrealDB version|How to use this'
}

say "every workspace has a user of its own, and it is an editor"
for database in t_acme t_globex; do
  users=$(sql "INFO FOR DB;" "${database#t_}" |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list) and found:
    found = found[0]
print(json.dumps((found or {}).get("users", {})))')
  echo "$users" | grep -q '"request"' || fail "$database has no request user: $users"
  echo "$users" | grep -q 'ROLES EDITOR' || fail "$database's request user is not an editor: $users"
done

# A row in each workspace to reach for.
sql "CREATE partner SET code = 'A-1', name = 'Acme partner', kind = 'customer', archived = false, version = 1;" acme >/dev/null
sql "CREATE partner SET code = 'G-1', name = 'Globex partner', kind = 'customer', archived = false, version = 1;" globex >/dev/null

say "it reads its own workspace"
mine=$(as_the_workspace t_acme t_acme "SELECT VALUE name FROM partner;")
echo "$mine" | grep -q "Acme partner" ||
  fail "the workspace's own user cannot read its own workspace: $mine"

say "it cannot read another workspace, in the same query stack"
theirs=$(as_the_workspace t_acme t_acme "USE DB t_globex; SELECT VALUE name FROM partner;")
echo "$theirs" | grep -q "Globex partner" &&
  fail "the escape is open: a request reached another workspace: $theirs"

say "it cannot write into another workspace either"
as_the_workspace t_acme t_acme "USE DB t_globex; CREATE partner SET code = 'X-1', name = 'Written from acme', kind = 'customer', archived = false, version = 1;" >/dev/null
written=$(sql "SELECT VALUE name FROM partner;" globex)
echo "$written" | grep -q "Written from acme" &&
  fail "the escape is open: a request wrote into another workspace: $written"

say "it cannot sign in against another workspace at all"
signed=$(as_the_workspace t_acme t_globex "SELECT VALUE name FROM partner;")
echo "$signed" | grep -q "Globex partner" &&
  fail "acme's user signed in to globex: $signed"

say "and it cannot make itself a way out"
# Every row of ADR 0023's table that says "refused". `DEFINE SEQUENCE` is the
# load-bearing one: it is why applying a module's schema stayed the server's
# work, and `src/modules/partners/schema.surql` has one.
for statement in \
  "INFO FOR NS;" \
  "INFO FOR ROOT;" \
  "REMOVE DATABASE t_globex;" \
  "REMOVE DATABASE t_acme;" \
  "DEFINE USER mine ON DATABASE PASSWORD 'x' ROLES OWNER;" \
  "DEFINE DATABASE t_mine;" \
  "DEFINE SEQUENCE probe_seq;"; do
  answer=$(as_the_workspace t_acme t_acme "$statement")
  echo "$answer" | grep -qi "not enough permissions" ||
    fail "a workspace's user was allowed to: $statement — $answer"
done

say "and the rest of its own workspace is still its own"
# The other half of the same table: what an EDITOR may do inside its own
# database. If a database upgrade took one of these away, the product would
# stop working rather than stop being safe — and this says which.
for statement in \
  "DEFINE TABLE OVERWRITE probe_t SCHEMALESS;" \
  "DEFINE FIELD OVERWRITE t ON probe_t TYPE option<string>;" \
  "DEFINE INDEX OVERWRITE probe_i ON probe_t FIELDS t;" \
  "DEFINE EVENT OVERWRITE probe_e ON TABLE probe_t WHEN \$event = 'CREATE' THEN {};" \
  "DEFINE FUNCTION OVERWRITE fn::probe() { RETURN 1; };" \
  "BEGIN; CREATE probe_t SET t = 'one'; COMMIT;" \
  "SELECT VALUE t FROM probe_t;" \
  "REMOVE EVENT probe_e ON TABLE probe_t;" \
  "REMOVE TABLE probe_t;"; do
  answer=$(as_the_workspace t_acme t_acme "$statement")
  echo "$answer" | grep -qi "not enough permissions" &&
    fail "a workspace's user was refused its own work: $statement — $answer"
done

say "a USE moves the session, not one batch"
# Not a defect of this product — nothing it sends says `USE`, and the guarded
# door now refuses it — but the reason that refusal exists. A connection is
# pooled and shared by every request for its workspace, so a `USE` that ever
# reached one would leave it pointing elsewhere for the rest of the process:
# every later request reading nothing, writing nothing, and saying it went
# fine. Three statements, one session.
moved=$(printf 'RETURN session::db();\nUSE DB t_globex; RETURN 1;\nRETURN session::db();\n' |
  "$SURREAL" sql --endpoint "$DB" --user request --pass "$(request_password t_acme)" \
    --auth-level database --ns yerly --db t_acme --json 2>&1 | tr -d ' \n')
case "$moved" in
  *t_globex*) ;;
  *) fail "the session did not move, so the guarded door's refusal needs rereading: $moved" ;;
esac

say "both workspaces still answer through the door"
serve acme 18601
serve globex 18602
for port in 18601 18602; do
  token=$(sign_in "$port")
  [ -n "$token" ] || fail "nobody could sign in on $port"
  answer=$(call "$port" "$token" partners.list '{"limit":5}')
  [ "$(printf '%s' "$answer" | tail -1)" = 200 ] ||
    fail "the workspace on $port could not be read through its own user: $answer"
done

# The server signs in as this user on every connection it opens, so a workspace
# whose user is gone — an older build's database, or one just put back from a
# takeout — would be unreachable. It is defined again instead, on the spot.
say "a workspace whose user was removed is served anyway"
sql "REMOVE USER request ON DATABASE;" globex >/dev/null
serve globex 18603
token=$(sign_in 18603)
[ -n "$token" ] || fail "a workspace that lost its user was not brought back"
answer=$(call 18603 "$token" partners.list '{"limit":5}')
[ "$(printf '%s' "$answer" | tail -1)" = 200 ] ||
  fail "a workspace that lost its user does not answer: $answer"
users=$(sql "INFO FOR DB;" globex | grep -c '"request"' || true)
[ "$users" -ge 1 ] || fail "the user was not put back"

# The path that was broken by the very change this rehearsal proves: granting a
# module applies its schema, and a module's schema may carry a `DEFINE
# SEQUENCE`. It was applied with the workspace's own user for half a day, so a
# grant on a module whose schema had moved failed for ever, after writing the
# row that says the module is granted. Partners stays granted, since sales
# needs it and a revoke is refused (`entitlement.needed_by`); a grant of a
# module already live applies its schema all the same.
say "granting a module still applies its schema"
sql "UPDATE _schema_version:partners SET fingerprint = 'moved on';" acme >/dev/null
xl admin entitlement grant --tenant acme --module partners --note "for a rehearsal" >/dev/null ||
  fail "granting a module with a sequence in its schema failed"
fingerprint=$(sql "SELECT VALUE fingerprint FROM _schema_version:partners;" acme)
echo "$fingerprint" | grep -q "moved on" &&
  fail "the grant did not apply the schema it says it applied: $fingerprint"

# The second session (spec 177). The workspace session above stays the
# request user. This one is the record a rule's SELECT runs as.
say "the alert reader reads a business table, no private row, and writes nothing"
command -v lsof >/dev/null || fail "lsof is how the connection count is read"
db_pid=$(lsof -nP -iTCP:"$DB_PORT" -sTCP:LISTEN -t 2>/dev/null | head -1)
[ -n "$db_pid" ] || fail "the database is not listening on $DB_PORT"
rss_kb() { ps -o rss= -p "$1" 2>/dev/null | awk '{print $1}'; }
established() {
  lsof -nP -a -p "$1" -iTCP -sTCP:ESTABLISHED 2>/dev/null |
    awk 'NR>1 { n++ } END { print n+0 }' || true
}
rss_before=$(rss_kb "$db_pid")
open_before=$(established "$db_pid")

seen=$(as_the_reader t_acme "SELECT name FROM partner WHERE code = 'A-1';")
echo "$seen" | grep -q "Acme partner" ||
  fail "the alert reader cannot read a business table: $seen"
private=$(as_the_reader t_acme "SELECT email, password_hash FROM app_user;")
echo "$private" | grep -q "owner@example.com" &&
  fail "the alert reader read a private row: $private"
as_the_reader t_acme "UPDATE partner SET name = 'changed by the reader' WHERE code = 'A-1';" >/dev/null
as_the_reader t_acme "CREATE partner SET code = 'Z-1', name = 'forged by the reader', kind = 'customer', archived = false, version = 1;" >/dev/null
kept=$(sql "SELECT VALUE name FROM partner;" acme)
echo "$kept" | grep -q "changed by the reader" &&
  fail "the alert reader wrote a business row: $kept"
echo "$kept" | grep -q "forged by the reader" &&
  fail "the alert reader created a business row: $kept"
echo "$kept" | grep -q "Acme partner" ||
  fail "the business row is gone after the reader tried to write: $kept"

# One held statement, so the count is a connection and not a request that
# has already closed. More than one extra is the failure. The 0.25 MiB in
# spec 176 is an estimate of one connection's buffers and is not a gate.
held="$WORK/alert-held.out"
curl -sf -X POST "http://127.0.0.1:$DB_PORT/signin" \
  -H 'content-type: application/json' \
  -H 'accept: application/json' \
  -d "{\"ns\":\"yerly\",\"db\":\"t_acme\",\"ac\":\"alert\",\"pass\":\"$(alert_password t_acme)\"}" \
  >"$WORK/alert-token" || fail "the held alert session could not sign in"
held_token=$(tr -d '" \n' <"$WORK/alert-token")
[ -n "$held_token" ] || fail "the held alert session was given an empty token"
curl -s -S -X POST "http://127.0.0.1:$DB_PORT/sql" \
  -H "authorization: Bearer $held_token" \
  -H 'accept: application/json' \
  -H 'surreal-ns: yerly' \
  -H 'surreal-db: t_acme' \
  --data-binary "SLEEP 2s;" >"$held" 2>&1 &
PIDS+=($!)
sleep 0.4
open_during=$(established "$db_pid")
wait "${PIDS[${#PIDS[@]}-1]}" || true
extra=$((open_during - open_before))
[ "$extra" -le 1 ] ||
  fail "more than one extra alert connection: $extra (before $open_before, during $open_during)"
rss_after=$(rss_kb "$db_pid")
if [ -n "$rss_before" ] && [ -n "$rss_after" ]; then
  delta=$(python3 -c 'import sys; print(f"{(int(sys.argv[2]) - int(sys.argv[1])) / 1024:.2f}")' "$rss_before" "$rss_after")
  say "the database moved $delta MiB while the alert reader was open; 0.25 is an estimate, not a gate"
else
  say "the database's memory was not readable; the 0.25 MiB estimate is not a gate"
fi

say "passed"
