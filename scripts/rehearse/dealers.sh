#!/usr/bin/env bash
# The dealer door (spec 086), over two servers on one real database:
#
# 1. Eight claims of one invitation's code at once: one key. Guard: the code's
#    own row, which the claim deletes in its transaction, so of two claims one
#    goes again and finds it gone (`xlarge_module_dealers::links::claim`).
# 2. Eight orders at once against one dealer's credit limit: never past it.
#    Guard: the dealer's turn, a row every order writes first in the
#    transaction that counts what the dealer's orders hold
#    (`xlarge_module_dealers::orders::place`). Each round raises the limit by
#    a thousand, so the round accepts exactly what the room left fits.
# 3. Eight sends of one order with one retry key at once: one order
#    (`once::call`).
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-4}
export XLARGE_RATE_PER_MINUTE=100000
export XLARGE_DEALER_DOOR=on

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

# door <port> <method> <path> <key or ""> <retry or ""> <body or ""> : body, then status
door() {
  curl -s -m 60 -w '\n%{http_code}' -X "$2" "http://127.0.0.1:$1$3" \
    -H "host: acme.d.test" -H 'content-type: application/json' \
    ${4:+-H "authorization: Bearer $4"} ${5:+-H "idempotency-key: $5"} \
    ${6:+-d "$6"}
}

# held : how many orders through the door the dealer holds
held() {
  sql "RETURN array::len(SELECT VALUE id FROM dealer_order WHERE state = 'held');" |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list): found = found[-1]
print(found)'
}

build
start_database
workspace acme
serve_many 18491
serve_many 18492
token=$(at 18491 "" auth.sign_in '{"email":"owner@example.com","password":"a long enough password"}' | head -1 | field token)
[ -n "$token" ] || fail "the owner could not sign in"
partner=$(at 18491 "$token" partners.create '{"name":"Aegean Supply","kind":"customer"}' | head -1 | field id)
[ -n "$partner" ] || fail "no partner"
at 18491 "$token" products.create '{"sku":"PAPER","name":"Filter paper","unit":"PCS"}' >/dev/null
status=$(at 18491 "$token" dealers.mark "{\"partner\":\"$partner\",\"creditLimit\":\"1000\"}" | tail -1)
[ "$status" = 200 ] || fail "the partner could not be made a dealer: $status"
status=$(at 18491 "$token" dealers.open_product '{"product":"PAPER","price":"100","vat":"KDV20"}' | tail -1)
[ "$status" = 200 ] || fail "the product could not be opened: $status"

say "two rounds: eight claims of one code at once over two servers"
for round in 1 2; do
  if [ "$round" = 2 ]; then
    status=$(at 18491 "$token" dealers.revoke "{\"id\":\"$partner\"}" | tail -1)
    [ "$status" = 200 ] || fail "the link could not be ended: $status"
  fi
  code=$(at 18491 "$token" dealers.invite "{\"id\":\"$partner\"}" | head -1 | field secret)
  [ -n "$code" ] || fail "no invitation"
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18491 + n % 2))
    (door "$port" POST /dealer/v1/claim "" "" \
      "{\"code\":\"$code\",\"business\":{\"id\":\"b$round$n\",\"name\":\"Cafe $n\"}}" >"$WORK/claim-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  claimed=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/claim-$n")" in
      200) claimed=$((claimed + 1)); key=$(head -1 "$WORK/claim-$n" | field key) ;;
      400) grep -q '"dealers.no_such_code"' "$WORK/claim-$n" ||
        fail "round $round, claim $n was refused with something other than the rule: $(head -1 "$WORK/claim-$n")" ;;
      *) fail "round $round, claim $n was answered $(tail -1 "$WORK/claim-$n"): $(head -1 "$WORK/claim-$n")" ;;
    esac
  done
  [ "$claimed" = 1 ] || fail "round $round: $claimed claims took one code, not 1"
  printf '  round %s: 1 key, 7 told the code is gone\n' "$round"
done
[ -n "${key:-}" ] || fail "no key"

say "$ROUNDS rounds: eight orders of 180.00 at once against the credit limit"
kept=0
for round in $(seq 1 "$ROUNDS"); do
  limit=$((1000 * round))
  version=$(at 18491 "$token" dealers.dealer "{\"id\":\"$partner\"}" | head -1 | field version)
  status=$(at 18491 "$token" dealers.update "{\"id\":\"$partner\",\"version\":$version,\"creditLimit\":\"$limit\"}" | tail -1)
  [ "$status" = 200 ] || fail "the limit could not be raised: $status"
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18491 + n % 2))
    (door "$port" POST /dealer/v1/orders "$key" "o$round-$n" \
      '{"lines":[{"sku":"PAPER","qty":"1.5"}]}' >"$WORK/order-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  accepted=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/order-$n")" in
      201) accepted=$((accepted + 1)) ;;
      400) grep -q '"dealers.over_credit"' "$WORK/order-$n" ||
        fail "round $round, order $n was refused with something other than the rule: $(head -1 "$WORK/order-$n")" ;;
      *) fail "round $round, order $n was answered $(tail -1 "$WORK/order-$n"): $(head -1 "$WORK/order-$n")" ;;
    esac
  done
  room=$((limit * 100 - kept * 18000))
  fits=$((room / 18000))
  [ "$fits" -gt 8 ] && fits=8
  kept=$((kept + accepted))
  now=$(held)
  [ "$accepted" = "$fits" ] && [ "$now" = "$kept" ] ||
    fail "round $round: $accepted accepted and $now held where $fits fit under $limit"
  printf '  round %s: %s accepted under %s, never past it\n' "$round" "$accepted" "$limit"
done

say "eight sends of one order with one retry key at once"
version=$(at 18491 "$token" dealers.dealer "{\"id\":\"$partner\"}" | head -1 | field version)
at 18491 "$token" dealers.update "{\"id\":\"$partner\",\"version\":$version,\"creditLimit\":null}" >/dev/null
before=$(held)
pids=()
for n in 1 2 3 4 5 6 7 8; do
  port=$((18491 + n % 2))
  (door "$port" POST /dealer/v1/orders "$key" "the-same-one" \
    '{"lines":[{"sku":"PAPER","qty":"1"}]}' >"$WORK/same-$n") &
  pids+=($!)
done
for pid in "${pids[@]}"; do wait "$pid"; done
for n in 1 2 3 4 5 6 7 8; do
  case "$(tail -1 "$WORK/same-$n")" in
    201) ;;
    409) grep -q '"once.in_flight"' "$WORK/same-$n" ||
      fail "send $n was refused with something other than in flight: $(head -1 "$WORK/same-$n")" ;;
    *) fail "send $n was answered $(tail -1 "$WORK/same-$n"): $(head -1 "$WORK/same-$n")" ;;
  esac
done
after=$(held)
[ "$after" = $((before + 1)) ] || fail "one retry key made $((after - before)) orders, not 1"
printf '  one order, however many sent it at once\n'

say "PASSED: one key a code, never past the limit, one order a retry key"
