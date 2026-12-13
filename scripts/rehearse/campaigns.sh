#!/usr/bin/env bash
# Campaigns (spec 123): one address added to a draft eight times at once, then
# eight sending passes at once over two servers on one real database.
#
# The rules: each address is a campaign's recipient once; each recipient is
# written to once, by the link its own mail carries; the campaigns never take
# more than their share of the day. The guards: the campaign's row, moved in
# the statement that adds to it while it is a draft; and the recipient's row,
# claimed at its state, with the day's counter row bumped, in one statement
# before its mail is queued: two passes at once meet on those rows.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000
# Sixty mails a day for the server, a quarter for campaigns: fifteen.
export XLARGE_MAIL_PER_DAY=60
export XLARGE_CAMPAIGN_SHARE=25
CAP=15

build
start_database
workspace acme
serve acme 18611
serve acme 18612
TOKEN=$(sign_in 18611)
[ -n "$TOKEN" ] || fail "sign in"

field_of() { head -1 | python3 -c "import json,sys; print(json.load(sys.stdin).get('$1', ''))"; }
counted() { sql "SELECT count() AS n FROM $1 GROUP ALL;" | one_number n; }

settings=$(call 18611 "$TOKEN" campaigns.settings '{}')
version=$(printf '%s' "$settings" | field_of version)
call 18611 "$TOKEN" campaigns.set_settings "{\"version\":${version:-0},\"sendingOn\":true}" | tail -1 | grep -q 200 ||
  fail "sending could not be turned on"

a_draft() {
  call 18611 "$TOKEN" campaigns.create "{\"title\":\"$1\",\"subject\":\"News\",\"body\":\"Our news.\",\"purpose\":\"Product news\",\"retentionUntil\":\"2030-01-01T00:00\"}" | field_of id
}

say "$ROUNDS rounds: one address added to a draft eight times at once"
for round in $(seq 1 "$ROUNDS"); do
  id=$(a_draft "Same $round")
  [ -n "$id" ] || fail "no campaign"
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18611 + n % 2))
    (call "$port" "$TOKEN" campaigns.add_recipients \
      "{\"id\":\"$id\",\"addresses\":\"same$round@example.com\"}" >"$WORK/add-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/add-$n")" in
      200) ;;
      409) grep -q '"db.conflict"' "$WORK/add-$n" ||
        fail "round $round, adding $n was refused with something else: $(head -1 "$WORK/add-$n")" ;;
      *) fail "round $round, adding $n was answered $(tail -1 "$WORK/add-$n"): $(head -1 "$WORK/add-$n")" ;;
    esac
  done
  rows=$(sql "SELECT count() AS n FROM campaign_recipient WHERE campaign = type::record('campaign', '$id') GROUP ALL;" | one_number n)
  [ "$rows" = 1 ] || fail "round $round: $rows recipients for one address"
  printf '  round %s: one recipient of eight addings\n' "$round"
done

say "$ROUNDS rounds: ten consented recipients, eight sending passes at once"
for round in $(seq 1 "$ROUNDS"); do
  id=$(a_draft "Ten $round")
  addresses=""
  for n in $(seq 1 10); do
    address="r$round-$n@example.com"
    call 18611 "$TOKEN" campaigns.record_consent \
      "{\"address\":\"$address\",\"givenOn\":\"2026-01-01\",\"how\":\"Ticked on the order form\"}" |
      tail -1 | grep -q 200 || fail "consent $address"
    addresses="$addresses$address\\n"
  done
  added=$(call 18611 "$TOKEN" campaigns.add_recipients "{\"id\":\"$id\",\"addresses\":\"$addresses\"}")
  version=$(printf '%s' "$added" | field_of version)
  call 18611 "$TOKEN" campaigns.schedule "{\"id\":\"$id\",\"version\":$version,\"sendAt\":\"2026-01-02T09:00\"}" |
    tail -1 | grep -q 200 || fail "schedule round $round"
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18611 + n % 2))
    (call "$port" "$TOKEN" campaigns.send_due '{}' >"$WORK/pass-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/pass-$n")" in
      200 | 409) ;;
      *) fail "round $round, pass $n was answered $(tail -1 "$WORK/pass-$n"): $(head -1 "$WORK/pass-$n")" ;;
    esac
  done
  mails=$(sql "SELECT count() AS n FROM mail WHERE about = 'campaign:$id' GROUP ALL;" | one_number n)
  queued=$(sql "SELECT count() AS n FROM campaign_recipient WHERE campaign = type::record('campaign', '$id') AND state = 'queued' GROUP ALL;" | one_number n)
  [ "$mails" = "$queued" ] || fail "round $round: $mails mails for $queued recipients queued"
  expected=$((CAP - (round - 1) * 10))
  [ "$expected" -gt 10 ] && expected=10
  [ "$expected" -lt 0 ] && expected=0
  [ "$queued" = "$expected" ] || fail "round $round: $queued queued, not $expected (a share of $CAP a day)"
  # Every mail's own link names its own recipient.
  sql "SELECT VALUE body FROM mail WHERE about = 'campaign:$id';" |
    python3 -c 'import json,sys,re; [print(t) for t in re.findall(r"unsubscribe\?t=([A-Za-z0-9_-]+)", sys.stdin.read())]' |
    sort -u >"$WORK/tokens"
  [ "$(wc -l <"$WORK/tokens" | tr -d ' ')" = "$queued" ] || fail "round $round: the links are not one a mail"
  while read -r token; do
    status=$(curl -s -o /dev/null -w '%{http_code}' -X POST "http://127.0.0.1:18611/mail/unsubscribe" \
      -H 'content-type: application/x-www-form-urlencoded' -d "t=$token")
    [ "$status" = 200 ] || fail "round $round: a mail's link was answered $status"
  done <"$WORK/tokens"
  printf '  round %s: %s queued, one mail each, every link its own\n' "$round" "$queued"
done
day=$(counted campaign_day)
[ "$day" = 1 ] || fail "$day day counters for one day"
total=$(sql "SELECT count() AS n FROM mail WHERE kind = 'campaign' GROUP ALL;" | one_number n)
[ "$total" -le "$CAP" ] || fail "$total campaign mails in a day of $CAP"

say "PASSED: an address is added once, a recipient written to once by its own link, and the day's share never passed"
