#!/usr/bin/env bash
# The instrument door (spec 096): eight senders posting at once to one
# channel, fifty readings each, over two servers on one real database.
#
# The rule: no reading is lost. Each sender's readings carry their own
# sequences, so eight batches at once write no sequence key in common, and
# a batch whose transaction met another is run again whole (`Handle::guarded`).
# The same sequence on the channel is one reading: a replay is not a second row.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000
export XLARGE_INSTRUMENT_DOOR=on

# serve_many <port> : one server for every workspace, each at its own name
serve_many() {
  "$BIN" --db "$DB" serve --domain d.test --port "$1" >"$WORK/serve-$1.log" 2>&1 &
  PIDS+=($!)
  wait_until_serving "$1" "$WORK/serve-$1.log"
}

# at <port> <token or ""> <action> <context> : body, then status
at() {
  curl -s -m 60 -w '\n%{http_code}' -X POST "http://127.0.0.1:$1/api/v1/action" \
    -H "host: acme.d.test" -H 'content-type: application/json' \
    ${2:+-H "authorization: Bearer $2"} \
    -d "{\"surfaceId\":\"\",\"action\":\"$3\",\"context\":$4}"
}

# send <port> <key> <file> : body, then status
send() {
  curl -s -m 60 -w '\n%{http_code}' -X POST "http://127.0.0.1:$1/instrument/v1/readings" \
    -H "host: acme.d.test" -H 'content-type: application/json' \
    -H "authorization: Bearer $2" --data-binary "@$3"
}

kept() {
  sql "RETURN array::len(SELECT VALUE id FROM instrument_reading);" |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list): found = found[-1]
print(found)'
}

build
start_database
workspace acme
# The laboratory's results and what they stand on; a module already granted
# is left as it is.
for module in uom partners products stock lab_methods lab_samples departments employees equipment calibration lab_results; do
  xl admin entitlement grant --tenant acme --module "$module" --note "for a rehearsal" >/dev/null 2>&1 || true
done
serve_many 18511
serve_many 18512
token=$(at 18511 "" auth.sign_in '{"email":"owner@example.com","password":"a long enough password"}' | head -1 | field token)
[ -n "$token" ] || fail "the owner could not sign in"
status=$(at 18511 "$token" equipment.create '{"code":"PH-1","name":"pH meter"}' | tail -1)
[ "$status" = 200 ] || fail "no instrument: $status"
unit=$(at 18511 "$token" uom.list '{}' | head -1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["rows"][0]["code"])')
channel=$(at 18511 "$token" lab_results.add_channel "{\"instrument\":\"PH-1\",\"code\":\"PH\",\"quantity\":\"pH\",\"unit\":\"$unit\"}" | head -1 | field id)
[ -n "$channel" ] || fail "no channel"
key=$(at 18511 "$token" lab_results.make_channel_key "{\"id\":\"$channel\",\"version\":1}" | head -1 | field key)
case "$key" in xli_*) ;; *) fail "no key: $key" ;; esac
status=$(at 18511 "$token" lab_results.set_instrument_door '{"open":true}' | tail -1)
[ "$status" = 200 ] || fail "the door could not be opened: $status"

say "$ROUNDS rounds: eight senders at once, fifty readings each"
for round in $(seq 1 "$ROUNDS"); do
  python3 - "$WORK" "$round" <<'EOF'
import json, sys
work, round = sys.argv[1], sys.argv[2]
for n in range(1, 9):
    readings = [
        {"value": "7.%02d" % i, "sequence": "%s-%d-%02d" % (round, n, i)}
        for i in range(50)
    ]
    open("%s/batch-%d.json" % (work, n), "w").write(json.dumps({"readings": readings}))
EOF
  before=$(kept)
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18511 + n % 2))
    (send "$port" "$key" "$WORK/batch-$n.json" >"$WORK/send-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  for n in 1 2 3 4 5 6 7 8; do
    [ "$(tail -1 "$WORK/send-$n")" = 200 ] ||
      fail "round $round, sender $n was answered $(tail -1 "$WORK/send-$n"): $(head -1 "$WORK/send-$n")"
    grep -q '"kept":50' "$WORK/send-$n" ||
      fail "round $round, sender $n: $(head -c 200 "$WORK/send-$n")"
  done
  after=$(kept)
  [ "$after" = $((before + 400)) ] ||
    fail "round $round: $((after - before)) readings kept, not 400"
  printf '  round %s: 400 readings kept, %s in all\n' "$round" "$after"
done

say "PASSED: no reading lost"
