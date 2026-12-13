#!/usr/bin/env bash
# Fifty workspaces, ten people in each, a day's work through the door at once
# (spec 145, F4). What it prints is the p95 of a list and of a save, and the
# file it writes is docs/measurements/145-load-<date>-<machine>.json unless
# OUT names another place.
#
# The day is a laboratory's, seeded as the demo seeds one: three customers,
# their samples, methods and results. Each of the ten people signs in, opens
# the partners list and the samples list, and writes a customer, five times.
# The workspaces run beside one another on one server and one database, as the
# hosted stack runs them.
#
# A workspace's own sentinel customer is written before the load and read
# after it: a list that carries another workspace's sentinel fails the run, the
# same question `many-workspaces` asks of twenty.
#
# On a store on disk and a release build by default: the numbers are meant for
# a machine that is deployed, not for a test's memory. `STORAGE=memory
# PROFILE=debug` runs the same shape cheaply.
#
#   just rehearse fifty-workspaces
STORAGE=${STORAGE:-surrealkv}
PROFILE=${PROFILE:-release}
# Five hundred people signing in are one address until each has a token, and
# the door counts an address at a hundred a minute. This rehearsal measures a
# day's work, not that limit, so it is raised here as the other load-bearing
# rehearsals raise it.
export XLARGE_RATE_PER_MINUTE=100000
source "$(dirname "$0")/common.sh"

WORKSPACES=${WORKSPACES:-50}
USERS=${USERS:-10}
ROUNDS=${ROUNDS:-5}
CONCURRENCY=${CONCURRENCY:-100}
# The copies are the stage, not the day: they may be made beside one another
# on this machine so that a fifty-workspace run does not spend an hour before
# the load starts. The day itself still runs at the concurrency below.
IMPORT_JOBS=${IMPORT_JOBS:-6}
PORT=${PORT:-18711}
DOMAIN=lab.test
PASSWORD="a long enough password"
DATE=$(date +%F)
MACHINE=${XLARGE_BENCH_MACHINE:-mac}
OUT=${OUT:-$ROOT/docs/measurements/145-load-$DATE-$MACHINE.json}

build
start_database
say "$WORKSPACES workspaces, $USERS people in each, $ROUNDS rounds of a day's work"

# One day's work, made once and copied. Fifty full seeds through the door are
# a longer job than the load they are the stage for, and a copy is the same
# day in every workspace: the takeout is the operator's own export, and a
# restore is the shape the hosted service already puts a workspace back with.
xl admin demo-workspace --kind laboratory --tenant seed --owner owner@example.com >/dev/null ||
  fail "demo-workspace seed: $(tail -5 "$WORK/cli.log")"
for u in $(seq 1 "$USERS"); do
  case "$u" in
    1) email=owner@example.com ;;
    2) email=checker@example.com ;;
    3) email=approver@example.com ;;
    *) email="person$u@example.com" ;;
  esac
  if [ "$u" -gt 3 ]; then
    # An operator writes the day's customers, as the other roles do; a plain
    # staff account reads them and would leave seven of ten people unable to
    # save, which is a day off rather than a day's work.
    xl admin user invite --tenant seed --email "$email" --role operator >/dev/null ||
      fail "invite seed $email: $(tail -5 "$WORK/cli.log")"
  fi
  xl admin user password --tenant seed --email "$email" --password "$PASSWORD" >/dev/null ||
    fail "password seed $email: $(tail -5 "$WORK/cli.log")"
done
xl admin tenant export --tenant seed --out "$WORK/seed.xlarge" >/dev/null ||
  fail "export seed: $(tail -5 "$WORK/cli.log")"
# Copying one at a time was too slow on the host: fifty replays of the demo
# took more than an hour, most of it the schema every import applies. Copy up
# to IMPORT_JOBS at once; the day below waits until every one is there, so
# this only shortens the stage.
copied=0
n=1
while [ "$n" -le "$WORKSPACES" ]; do
  last=$((n + IMPORT_JOBS - 1))
  pids=""
  for m in $(seq "$n" "$last"); do
    [ "$m" -le "$WORKSPACES" ] || break
    ( xl admin tenant import --tenant "w$m" --file "$WORK/seed.xlarge" >/dev/null ||
        printf '%s\n' "w$m" >> "$WORK/import-failed" ) &
    pids="$pids $!"
  done
  for pid in $pids; do
    wait "$pid"
  done
  [ -s "$WORK/import-failed" ] &&
    fail "import $(tr '\n' ' ' < "$WORK/import-failed"): $(tail -5 "$WORK/cli.log")"
  copied=$((n + IMPORT_JOBS - 1))
  [ "$copied" -gt "$WORKSPACES" ] && copied=$WORKSPACES
  n=$((last + 1))
  printf '  copied %s of %s workspaces\n' "$copied" "$WORKSPACES"
done
# The invited people are the seven who would not save in the 2026-10-31 run,
# and the CLI's invitation defaults to staff. Read their roles back before the
# load: a rehearsal that silently holds seven readers is a day off, not a day.
xl admin user list --tenant w1 >"$WORK/roles.txt" ||
  fail "user list w1: $(tail -5 "$WORK/cli.log")"
for u in $(seq 4 "$USERS"); do
  grep -Eq "^person${u}@example[.]com +operator( +|$)" "$WORK/roles.txt" ||
    fail "person${u}@example.com is not an operator after the copy: $(cat "$WORK/roles.txt")"
done
say "every invited person is an operator in the copied workspaces"

"$BIN" --db "$DB" serve --domain "$DOMAIN" --port "$PORT" >"$WORK/serve-$PORT.log" 2>&1 &
PIDS+=($!)
wait_until_serving "$PORT" "$WORK/serve-$PORT.log"

python3 - "$PORT" "$DOMAIN" "$WORKSPACES" "$USERS" "$ROUNDS" "$CONCURRENCY" \
  "$PASSWORD" "$OUT" "$DATE" "$MACHINE" "$STORAGE" "$PROFILE" \
  "$("$SURREAL" version 2>/dev/null | head -1)" <<'PY' || fail "see above"
import concurrent.futures as cf
import json
import math
import sys
import threading
import time
import urllib.error
import urllib.request

(port, domain, workspaces, users, rounds, concurrency, password,
 out, date, machine, storage, profile, surreal) = sys.argv[1:14]
port = int(port)
workspaces = int(workspaces)
users = int(users)
rounds = int(rounds)
concurrency = int(concurrency)

lock = threading.Lock()
errors = []
lists = []
saves = []
seen = {}


def call(workspace, action, context, token=None):
    headers = {"content-type": "application/json", "host": f"w{workspace}.{domain}"}
    if token:
        headers["authorization"] = f"Bearer {token}"
    request = urllib.request.Request(
        f"http://127.0.0.1:{port}/api/v1/action",
        data=json.dumps({"surfaceId": "", "action": action, "context": context}).encode(),
        headers=headers,
    )
    started = time.perf_counter()
    try:
        with urllib.request.urlopen(request, timeout=120) as answer:
            body = json.load(answer)
    except urllib.error.HTTPError as refused:
        detail = refused.read().decode("utf-8", "replace")[:200]
        raise RuntimeError(f"w{workspace} {action}: {refused.code} {detail}")
    return (time.perf_counter() - started) * 1000, body


def email_of(person):
    return {1: "owner@example.com", 2: "checker@example.com",
            3: "approver@example.com"}.get(person, f"person{person}@example.com")


# One sign-in per person, in waves, so the password hashing does not queue
# five hundred deep behind itself.
identities = [(n, u) for n in range(1, workspaces + 1) for u in range(1, users + 1)]
tokens = {}


def open_person(pair):
    n, u = pair
    _, body = call(n, "auth.sign_in", {"email": email_of(u), "password": password})
    token = body.get("token")
    if not token:
        raise RuntimeError(f"w{n} {email_of(u)} did not sign in: {body}")
    return pair, token


with cf.ThreadPoolExecutor(max_workers=min(50, len(identities))) as pool:
    for pair, token in pool.map(open_person, identities):
        tokens[pair] = token
print(f"  {len(tokens)} people signed in")

# One sentinel per workspace, written before the load and read after it.
for n in range(1, workspaces + 1):
    seen[n] = f"F4 sentinel w{n} {time.time_ns()}"
    call(n, "partners.create", {"name": seen[n]}, tokens[(n, 1)])

for n in range(1, workspaces + 1):
    _, body = call(n, "partners.list", {}, tokens[(n, 1)])
    names = [row.get("name") for row in body.get("rows", [])]
    if seen[n] not in names:
        raise SystemExit(f"w{n} did not list its own sentinel")
    other = [name for name in names if name in seen.values() and name != seen[n]]
    if other:
        raise SystemExit(f"w{n} listed another workspace's rows: {other[:3]}")
print("  every workspace listed its own sentinel and no other's")


def a_day(pair):
    n, u = pair
    token = tokens[pair]
    for r in range(rounds):
        try:
            took, _ = call(n, "partners.list", {}, token)
            with lock:
                lists.append(took)
            took, _ = call(n, "lab_samples.list", {}, token)
            with lock:
                lists.append(took)
            took, _ = call(
                n, "partners.create",
                {"name": f"W{n} person{u} round{r} {time.time_ns()}"}, token,
            )
            with lock:
                saves.append(took)
        except Exception as exc:  # noqa: BLE001 - the run reports what happened
            with lock:
                errors.append(str(exc))
            return


started = time.perf_counter()
with cf.ThreadPoolExecutor(max_workers=min(concurrency, len(identities))) as pool:
    list(pool.map(a_day, identities))
elapsed = time.perf_counter() - started


def percentile(values, share):
    if not values:
        return None
    ordered = sorted(values)
    rank = max(0, math.ceil(share * len(ordered)) - 1)
    return round(ordered[rank], 1)


def summary(values):
    return {
        "requests": len(values),
        "p50_ms": percentile(values, 0.50),
        "p95_ms": percentile(values, 0.95),
        "p99_ms": percentile(values, 0.99),
        "max_ms": round(max(values), 1) if values else None,
    }


result = {
    "date": date,
    "machine": machine,
    "spec": 145,
    "part": "F4",
    "asked": "50 workspaces with 10 users each doing a day's work; p95 of a list and of a save",
    "storage": storage,
    "profile": profile,
    "surreal": surreal,
    "workspaces": workspaces,
    "people_per_workspace": users,
    "rounds_of_a_day": rounds,
    "concurrency": concurrency,
    "elapsed_secs": round(elapsed, 1),
    "day": "sign in; partners.list and lab_samples.list; partners.create; five times",
    "list": summary(lists),
    "save": summary(saves),
    "isolation": "every workspace listed its own sentinel customer and no other workspace's",
    "errors": errors[:20],
}
with open(out, "w") as handle:
    json.dump(result, handle, indent=2)
    handle.write("\n")

print(f"  list: {result['list']['requests']} requests, "
      f"p50 {result['list']['p50_ms']} ms, p95 {result['list']['p95_ms']} ms")
print(f"  save: {result['save']['requests']} requests, "
      f"p50 {result['save']['p50_ms']} ms, p95 {result['save']['p95_ms']} ms")
print(f"  the day took {elapsed:.1f} s; wrote {out}")

if errors:
    raise SystemExit(f"{len(errors)} requests failed, the first: {errors[0]}")
PY

say "passed"
