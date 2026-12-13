#!/usr/bin/env bash
# The deployment guide's restore: a workspace in use, taken out as a file, put
# back under another name, and opened.
#
# Found: a restored workspace could open no module screen, because what it may
# use is not in its takeout; and changes made on the command line were missing
# from the chain.
source "$(dirname "$0")/common.sh"

build
start_database
workspace acme
xl admin user invite --tenant acme --email colleague@example.com >/dev/null || fail "invite"
xl admin user role --tenant acme --email colleague@example.com --to manager >/dev/null || fail "role"
xl admin tenant export --tenant acme --out "$WORK/acme.xlarge" >/dev/null || fail "export"

# The typo an operator makes on the way: the live key instead of a new one. It
# has to be refused before a byte is written, because what follows a restore is
# a whole database being replayed with the server's own hand.
say "a takeout put back onto a workspace that already exists"
if xl admin tenant import --tenant acme --file "$WORK/acme.xlarge" >"$WORK/onto-live"; then
  fail "a takeout was replayed into a workspace that already exists"
fi
cat "$WORK/onto-live"
people=$(xl admin user list --tenant acme | grep -c '@')
[ "$people" = 2 ] || fail "the live workspace's people changed: $people"

# And a takeout whose file keys name somebody else. Refused whole, so no bytes
# land outside the workspace being restored.
# A takeout is a first line saying what it is and how many files follow, then a
# line for each file (spec 012).
python3 - "$WORK/acme.xlarge" "$WORK/hostile.xlarge" <<'PY'
import base64, json, sys
lines = open(sys.argv[1]).read().splitlines()
header = json.loads(lines[0])
lines.append(json.dumps(
    {"key": "tenants/stranger/planted", "bytes": base64.b64encode(b"planted").decode()}
))
header["files"] += 1
lines[0] = json.dumps(header)
open(sys.argv[2], "w").write("\n".join(lines) + "\n")
PY
say "a takeout whose file keys name another workspace"
if xl admin tenant import --tenant acme_hostile --file "$WORK/hostile.xlarge" >"$WORK/hostile"; then
  fail "a takeout whose file keys name another workspace was accepted"
fi
cat "$WORK/hostile"
if [ -e "$XLARGE_FILES/tenants/stranger/planted" ]; then
  fail "a restore wrote into another workspace's folder"
fi

# What `xlarge restore` does with a server: the takeout is tried under a
# throwaway name, and only then is the workspace deleted and put back under its
# own key. Until 2026-12-04 the last step was refused, with the data gone.
say "a workspace deleted, and put back under its own key"
xl admin tenant restore-check --file "$WORK/acme.xlarge" || fail "restore-check --file"
xl admin tenant end-sessions --tenant acme || fail "end-sessions"
xl admin tenant delete --tenant acme --yes >/dev/null || fail "delete"
if xl admin tenant import --tenant acme --file "$WORK/acme.xlarge" >"$WORK/onto-deleted"; then
  fail "a plain import took a deleted workspace's key"
fi
xl admin tenant import --tenant acme --file "$WORK/acme.xlarge" --over-deleted || fail "import --over-deleted"
people=$(xl admin user list --tenant acme | grep -c '@')
[ "$people" = 2 ] || fail "the people did not come back: $people"
serve acme 18122
[ -n "$(sign_in 18122)" ] || fail "nobody can sign in to the workspace put back"

started=$(date +%s)
xl admin tenant import --tenant acme_restored --file "$WORK/acme.xlarge" >/dev/null || fail "import"
echo "restored in $(( $(date +%s) - started )) s, indexes built after the rows"

say "what the restored workspace may use"
xl admin entitlement list --tenant acme_restored | tee "$WORK/granted"
grep -q "partners .*live" "$WORK/granted" || fail "partners is not granted"
chain=$(xl admin audit --tenant acme_restored)
echo "$chain"
[[ "$chain" == *"whole: 8 entries"* ]] || fail "create, owner, code, password, invite, code, role, import"

serve acme_restored 18121
TOKEN=$(sign_in 18121)
status=$(curl -s -o /dev/null -w "%{http_code}" -X POST http://127.0.0.1:18121/api/v1/action \
  -H 'content-type: application/json' -H "authorization: Bearer $TOKEN" \
  -d '{"surfaceId":"","action":"screen:partners.list","context":{}}')
echo "the partner screen of the restored workspace: $status"
[ "$status" = 200 ] || fail "the restored workspace cannot open its screens"
say "passed"
