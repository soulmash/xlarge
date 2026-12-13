#!/usr/bin/env bash
# One server, twenty workspaces, load on all of them at once (spec 004 §3,
# ADR 0026): every workspace reads its own rows and nobody else's, and the
# quiet ones are not starved by the busiest.
#
# The busiest workspace has sixty-four writers making customers as fast as the
# server lets them; every other workspace has two readers listing its own. What
# is printed is each quiet workspace's slowest read, quiet and under load, and
# the rehearsal fails if a read comes back with another workspace's row, or a
# quiet workspace's slowest read under load passes the ceiling.
#
#   STORAGE=surrealkv PROFILE=release just rehearse many-workspaces
source "$(dirname "$0")/common.sh"

WORKSPACES=${WORKSPACES:-20}
SECONDS_OF_LOAD=${SECONDS_OF_LOAD:-20}
CEILING_MS=${CEILING_MS:-1000}
PORT=${PORT:-18701}
DOMAIN=lab.test

build
start_database
say "$WORKSPACES workspaces"
for n in $(seq 1 "$WORKSPACES"); do
  xl admin tenant create --tenant "w$n" --name "Workspace $n" --owner owner@example.com >/dev/null ||
    fail "tenant create w$n"
  xl admin user password --tenant "w$n" --email owner@example.com \
    --password "a long enough password" >/dev/null || fail "user password w$n"
done

# One server for all of them, each at its own address under the domain.
"$BIN" --db "$DB" serve --domain "$DOMAIN" --port "$PORT" >"$WORK/serve-$PORT.log" 2>&1 &
PIDS+=($!)
wait_until_serving "$PORT" "$WORK/serve-$PORT.log"

python3 - "$PORT" "$DOMAIN" "$WORKSPACES" "$SECONDS_OF_LOAD" "$CEILING_MS" <<'PY' || fail "see above"
import concurrent.futures as cf
import json
import sys
import threading
import time
import urllib.error
import urllib.request

port, domain = sys.argv[1], sys.argv[2]
workspaces, seconds, ceiling = int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5])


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
        with urllib.request.urlopen(request, timeout=60) as answer:
            body = json.load(answer)
    except urllib.error.HTTPError as refused:
        raise SystemExit(f"w{workspace} {action}: {refused.code} {refused.read().decode()[:200]}")
    return (time.perf_counter() - started) * 1000, body


tokens = {}
for n in range(1, workspaces + 1):
    tokens[n] = call(n, "auth.sign_in", {"email": "owner@example.com", "password": "a long enough password"})[1]["token"]
    for i in range(20):
        call(n, "partners.create", {"name": f"W{n} customer {i}"}, tokens[n])

foreign = []


def read(n):
    took, body = call(n, "partners.list", {}, tokens[n])
    for row in body["rows"]:
        if not row["name"].startswith(f"W{n} "):
            foreign.append((n, row["name"]))
    return took


def slowest_reads(rounds):
    worst = {}
    for n in range(2, workspaces + 1):
        worst[n] = max(read(n) for _ in range(rounds))
    return worst


quiet = slowest_reads(5)

stop = threading.Event()
written = [0]


def writer(k):
    while not stop.is_set():
        call(1, "partners.create", {"name": f"W1 busy {k} {time.time()}"}, tokens[1])
        written[0] += 1


loaded = {n: 0.0 for n in range(2, workspaces + 1)}


def reader(n):
    while not stop.is_set():
        loaded[n] = max(loaded[n], read(n))


with cf.ThreadPoolExecutor(64 + 2 * (workspaces - 1)) as pool:
    jobs = [pool.submit(writer, k) for k in range(64)]
    jobs += [pool.submit(reader, n) for n in range(2, workspaces + 1) for _ in range(2)]
    time.sleep(seconds)
    stop.set()
    for job in jobs:
        job.result()

print(f"  the busiest workspace wrote {written[0]} customers in {seconds}s")
print(f"  {'workspace':<10} {'quiet ms':>9} {'under load ms':>14}")
starved = []
for n in range(2, workspaces + 1):
    print(f"  w{n:<9} {quiet[n]:>9.1f} {loaded[n]:>14.1f}")
    if loaded[n] > ceiling:
        starved.append(n)
if foreign:
    raise SystemExit(f"a workspace read another's rows: {foreign[:5]}")
if starved:
    raise SystemExit(f"slower than {ceiling} ms under load: {starved}")
print("  every workspace read its own rows and nobody else's")
PY

say "passed"
