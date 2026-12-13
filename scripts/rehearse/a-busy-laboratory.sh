#!/usr/bin/env bash
# A busy laboratory: ten thousand samples in one workspace, and how long every
# laboratory list takes to answer its first page. Spec 004 asks for under a
# second, measured on disk in a release build:
#
#   STORAGE=surrealkv PROFILE=release just rehearse a-busy-laboratory
#
# and the printed table goes into spec 004 (a private design note) with the machine and the date.
#
# Seeded through the door — every sample received, booked and measured by the
# actions a person's buttons call — because what is timed is the lists a real
# workspace has: the frozen limits on every booked test, the chain of custody
# behind every sample, the audit chain behind every write. A table filled by
# hand would be timing a workspace nobody could have.
#
# Each list is asked five times and the slowest answer is the one reported: a
# person waits for the slow one, not the average.
source "$(dirname "$0")/common.sh"

SAMPLES=${SAMPLES:-10000}
CUSTOMERS=${CUSTOMERS:-200}
# Of the samples, how many arrived against a customer's request, how many have
# a result entered, and how many of those were checked and signed.
REQUESTED=${REQUESTED:-2000}
MEASURED=${MEASURED:-3000}
SIGNED=${SIGNED:-500}
CEILING_MS=${CEILING_MS:-1000}
PORT=${PORT:-18601}

VERTICAL="${VERTICAL:-laboratory}"
if [ ! -d "$ROOT/src/modules/lab_samples" ]; then
  fail "a-busy-laboratory measures the laboratory (spec 004): run it in xlarge-lims, which carries the laboratory kind and modules (spec 207)"
fi

build
start_database
xl admin tenant create --tenant acme --name acme --owner owner@example.com \
  --vertical "$VERTICAL" >/dev/null || fail "tenant create"
xl admin user password --tenant acme --email owner@example.com \
  --password "a long enough password" >/dev/null || fail "user password"
serve acme "$PORT"
TOKEN=$(sign_in "$PORT")
[ -n "$TOKEN" ] || fail "sign in"

say "seeding $SAMPLES samples through the door"
python3 - "$PORT" "$TOKEN" "$SAMPLES" "$CUSTOMERS" "$REQUESTED" "$MEASURED" "$SIGNED" <<'PY' ||
import concurrent.futures as cf
import json
import sys
import time
import urllib.error
import urllib.request

port, owner = sys.argv[1], sys.argv[2]
samples, customers, requested, measured, signed = map(int, sys.argv[3:8])


def call(action, context, token=owner):
    body = json.dumps({"surfaceId": "", "action": action, "context": context}).encode()
    request = urllib.request.Request(
        f"http://127.0.0.1:{port}/api/v1/action",
        data=body,
        headers={"content-type": "application/json", "authorization": f"Bearer {token}"},
    )
    try:
        with urllib.request.urlopen(request, timeout=120) as answer:
            return json.load(answer)
    except urllib.error.HTTPError as refused:
        raise SystemExit(f"{action}: {refused.code} {refused.read().decode()[:300]}")


def many(what, items, work, workers=16):
    started = time.time()
    with cf.ThreadPoolExecutor(workers) as pool:
        done = list(pool.map(work, items))
    print(f"  {what:<28} {len(done):>6} in {time.time() - started:6.1f}s", flush=True)
    return done


def person(email, role):
    call("identity.invite", {"email": email, "name": email, "role": role})
    call("identity.set_password", {"email": email, "password": "a long enough password"})
    return call("auth.sign_in", {"email": email, "password": "a long enough password"}, "")["token"]


# The people: the owner measures, a checker checks, a manager signs.
checker = person("checker@example.com", "manager")
approver = person("approver@example.com", "operator")
me = next(u for u in call("identity.list", {"limit": 200})["rows"] if u["email"] == "owner@example.com")
card = call("employees.create", {"name": "Owner"})
card = call("employees.link_user", {"id": card["id"], "version": card["version"], "user": me["id"]})
# Somebody else says what the owner may run: nobody authorises themselves
# (ISO/IEC 17025 §6.2, the phase-3 audit). The checker is a manager.
for method in ["PH", "EC", "TURB"]:
    call("lab_methods.authorise", {"method": method, "employee": card["id"]}, checker)
panel = next(p for p in call("lab_methods.panels", {})["rows"] if p["code"] == "DW")

partners = many(
    "customers", range(customers), lambda n: call("partners.create", {"name": f"Customer {n}"})
)


def asked(n):
    request = call("lab_samples.ask", {"partner": partners[n % customers]["id"]})
    call("lab_samples.decide", {"id": request["id"], "state": "accepted"})
    return request


requests = many("requests, accepted", range(requested), asked)


def received(n):
    context = {"description": f"Well water {n}", "storedAt": f"Fridge {n % 12}"}
    if n < requested:
        context["request"] = requests[n]["id"]
    return call("lab_samples.receive", context)


received_samples = many("samples received", range(samples), received)
booked = many(
    "panels booked (3 tests each)",
    received_samples,
    lambda sample: call("lab_samples.book_panel", {"id": sample["id"], "panel": panel["id"]}),
)
tests = [test for answer in booked for test in answer["booked"]]
many(
    "results entered",
    tests[:measured],
    lambda test: call("lab_results.enter", {"id": test["id"], "value": "7.2"}),
)
many(
    "results verified",
    tests[:signed],
    lambda test: call("lab_results.verify", {"id": test["id"]}, checker),
)
many(
    "results approved",
    tests[:signed],
    lambda test: call("lab_results.approve", {"id": test["id"]}, approver),
)


def run(n):
    opened = call("lab_samples.open_run", {"title": f"Bench {n}"})
    for test in tests[measured + n * 10 : measured + n * 10 + 10]:
        call("lab_samples.add_to_run", {"id": opened["id"], "test": test["id"]})
    return opened


many("runs of ten", range(20), run, workers=4)
PY
  fail "seeding"

say "the first page of every laboratory list, slowest of five"
python3 - "$PORT" "$TOKEN" "$CEILING_MS" <<'PY' || fail "a list was slower than ${CEILING_MS} ms"
import json
import sys
import time
import urllib.error
import urllib.request

port, token, ceiling = sys.argv[1], sys.argv[2], int(sys.argv[3])


def ask(action, context):
    body = json.dumps({"surfaceId": "", "action": action, "context": context}).encode()
    request = urllib.request.Request(
        f"http://127.0.0.1:{port}/api/v1/action",
        data=body,
        headers={"content-type": "application/json", "authorization": f"Bearer {token}"},
    )
    started = time.perf_counter()
    try:
        with urllib.request.urlopen(request, timeout=60) as answer:
            found = json.load(answer)
    except urllib.error.HTTPError as refused:
        raise SystemExit(f"{action}: {refused.code} {refused.read().decode()[:300]}")
    return (time.perf_counter() - started) * 1000, found


# One sample from the middle, for the lists that are about one.
middle = ask("lab_samples.list", {"limit": 200})[1]["rows"][-1]["id"]
lists = [
    ("lab_methods.list", {}),
    ("lab_methods.specs", {}),
    ("lab_methods.panels", {}),
    ("lab_samples.requests", {}),
    ("lab_samples.list", {}),
    ("lab_samples.acceptance_rules", {}),
    ("lab_samples.runs", {}),
    ("lab_samples.bench", {}),
    ("lab_samples.labels", {}),
    ("lab_samples.tests", {"sample": middle}),
    ("lab_samples.custody", {"sample": middle}),
    ("lab_results.worklist", {}),
    ("lab_results.list", {}),
    ("lab_reports.samples", {}),
    ("customer_portal.links", {}),
    ("screen:lab_samples.requests", {}),
    ("screen:lab_samples.list", {}),
    ("screen:lab_samples.runs", {}),
    ("screen:lab_results.list", {}),
    ("screen:lab_reports.list", {}),
    ("screen:lab_methods.list", {}),
]
slow = []
print(f"  {'list':<32} {'rows':>5} {'slowest ms':>11}")
for action, context in lists:
    times, rows = [], 0
    for _ in range(5):
        took, found = ask(action, context)
        times.append(took)
        if isinstance(found, dict):
            rows = len(found.get("rows", []))
    worst = max(times)
    print(f"  {action:<32} {rows:>5} {worst:>11.1f}", flush=True)
    if worst > ceiling:
        slow.append(action)
if slow:
    raise SystemExit(f"slower than {ceiling} ms: {', '.join(slow)}")
PY

say "passed"
