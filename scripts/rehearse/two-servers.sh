#!/usr/bin/env bash
# Two servers on one database, a crowd saving at once on both. Every save is
# answered, every save is in the audit chain, and the chain is whole.
#
# Found: a request that cloned the driver's session raced the session's own
# set-up and was refused with "Specify a namespace to use".
source "$(dirname "$0")/common.sh"
SAVES=${SAVES:-200}

build
start_database
workspace acme
serve acme 18101
serve acme 18102
TOKEN=$(sign_in 18101)
[ -n "$TOKEN" ] || fail "sign in"

say "$SAVES saves, split between two servers"
jobs=()
for n in $(seq 1 "$SAVES"); do
  port=$((18101 + n % 2))
  curl -s -m 30 -o /dev/null -w "%{http_code}\n" -X POST "http://127.0.0.1:$port/api/v1/action" \
    -H 'content-type: application/json' -H "authorization: Bearer $TOKEN" \
    -d "{\"surfaceId\":\"\",\"action\":\"partners.create\",\"context\":{\"name\":\"Partner $n\"}}" \
    >>"$WORK/answers" &
  jobs+=($!)
done
for job in "${jobs[@]}"; do wait "$job"; done

answered=$(grep -c '^200$' "$WORK/answers")
echo "answered 200: $answered of $SAVES"
[ "$answered" -eq "$SAVES" ] || fail "$(sort "$WORK/answers" | uniq -c | tr '\n' ' ')"
if grep -h "AUDIT NOT WRITTEN\|Specify a namespace" "$WORK"/serve-*.log; then fail "see above"; fi
chain=$(xl admin audit --tenant acme)
echo "$chain"
# What the chain actually holds, by action. A count on its own says "205 where
# 204 was expected" and leaves the next person guessing which entry is the odd
# one; this says which.
echo "the chain, by action:"
sql "SELECT action, count() AS n FROM audit GROUP BY action ORDER BY action;" |
  python3 -c 'import json,sys
for line in sys.stdin:
    try:
        found = json.loads(line)
    except ValueError:
        continue
    while isinstance(found, list) and found and isinstance(found[0], list):
        found = found[0]
    for row in found if isinstance(found, list) else []:
        print("  {:<28} {}".format(row.get("action"), row.get("n")))'

# Four set-up entries, one per save, and one for the sign-in above: the door
# itself has been in the chain since the phase-2 audit (ADR 0011), and this
# number going back to SAVES + 4 would mean it had quietly left again.
[[ "$chain" == *"whole: $((SAVES + 5)) entries"* ]] ||
  fail "the chain should hold every save, the four set-up entries and the sign-in"
signed_in=$(sql "SELECT count() AS n FROM audit WHERE action = 'auth.signed_in' GROUP ALL;" |
  one_number n)
echo "the door in the chain: $signed_in sign-in"
[ "$signed_in" = "1" ] ||
  fail "this rehearsal signs in once and the chain says it happened $signed_in time(s)"
say "passed"
