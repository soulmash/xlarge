#!/usr/bin/env bash
# Single sign-on raced by eight at once over two servers on one real database
# (spec 074; ADR 0014, the write-skew rule of 2026-10-06).
#
# Two races, each with the guard that keeps it named:
#
# - eight people coming back with one sign-in's `state` at once: one session,
#   seven refusals. Guard: the `state` is spent in one statement that
#   creates its own record (`CREATE sso_spent:<digest>`).
# - eight subjects at the provider claiming one account at once: one binding,
#   one session. Guard: the binding's record is keyed by the issuer and the
#   subject, with a unique index on its account.
#
# The provider is the walk's fake one, inside each server
# (`XLARGE_WALK_PROVIDER`, a debug build only); its browser half is this
# script, which writes the code from the request as the walk does. The
# in-memory test races these eight at a time (`platform/tests/sso.rs`); this
# proves what two servers on one surrealkv store do. Each writer comes from an
# address of its own, through the trusted proxy's header, so the door's count
# of refusals is each caller's and not the race's.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
WRITERS=${WRITERS:-8}
[ "$PROFILE" = debug ] || fail "the walk's provider is in a debug build only"

refusal_code() { python3 -c 'import json,sys
try: print(json.load(sys.stdin).get("code",""))
except Exception: print("")'; }
must_work() {
  local what=$1 file=$2
  [ "$(tail -1 "$file")" = 200 ] || fail "$what: $(head -1 "$file")"
}

# The provider's sign-in page, as the person at it: from the answer to
# auth.single_sign_on_start, what the tab brings back — the flow it kept, the
# state, and a code written for <email> and <subject> from the request.
# provider_return <email> <subject> < start answer
provider_return() {
  python3 -c '
import base64, json, sys, urllib.parse
answer = json.loads(sys.stdin.read().splitlines()[0])
link = answer["secretLink"]
asked = dict(urllib.parse.parse_qsl(urllib.parse.urlsplit(link).query))
written = {"email": sys.argv[1], "sub": sys.argv[2], "nonce": asked["nonce"],
           "client_id": asked["client_id"], "redirect_uri": asked["redirect_uri"],
           "code_challenge": asked["code_challenge"]}
code = "walk." + base64.urlsafe_b64encode(json.dumps(written).encode()).decode().rstrip("=")
print(json.dumps({"flow": answer["signInFlow"], "state": asked["state"], "code": code}))' "$1" "$2"
}

# race <file> <context json>... : each brought back at once, alternating
# between the two servers, each from an address of its own; every answer on
# its own line, status, tab, body.
race() {
  local out=$1
  shift
  : >"$out"
  local n=0 pids=()
  for context in "$@"; do
    n=$((n + 1))
    port=$((18431 + n % 2))
    (
      body=$(curl -s -m 30 -w '\n%{http_code}' -X POST "http://127.0.0.1:$port/api/v1/action" \
        -H 'content-type: application/json' -H "x-real-ip: 10.0.0.$n" \
        -d "{\"surfaceId\":\"\",\"action\":\"auth.single_sign_on\",\"context\":$context}")
      printf '%s\t%s\n' "$(printf '%s' "$body" | tail -1)" "$(printf '%s' "$body" | head -1 | tr -d '\t')" >>"$out"
    ) &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
}

# tally <file> : prints "landed refused", fails on any other answer.
tally() {
  local file=$1 landed=0 refused=0
  while IFS=$'\t' read -r status body; do
    if [ "$status" = 200 ]; then
      landed=$((landed + 1))
    elif [ "$(printf '%s' "$body" | refusal_code)" = auth.single_sign_on_refused ]; then
      refused=$((refused + 1))
    else
      fail "an answer that was neither a session nor a refusal: $status $body"
    fi
  done <"$file"
  echo "$landed $refused"
}

build
start_database
workspace acme
python3 -c 'import secrets; print(secrets.token_hex(32))' >"$WORK/sealing.key"
export XLARGE_WALK_PROVIDER=on XLARGE_PUBLIC_URL=http://127.0.0.1:18431 \
  XLARGE_SEALING_KEY_FILE="$WORK/sealing.key"
serve acme 18431 --client-address-header x-real-ip --trusted-proxy 127.0.0.1
serve acme 18432 --client-address-header x-real-ip --trusted-proxy 127.0.0.1
TOKEN=$(sign_in 18431)
[ -n "$TOKEN" ] || fail "sign in"

say "the owner connects the provider, and invites two people"
call 18431 "$TOKEN" identity.connect_single_sign_on \
  '{"issuer":"https://idp.walk.example","clientId":"xl-walk","clientSecret":"walk-secret","name":"Acme","domains":"example.com"}' \
  >"$WORK/connected"
must_work identity.connect_single_sign_on "$WORK/connected"
for who in ayse mert; do
  call 18431 "$TOKEN" identity.invite "{\"email\":\"$who@example.com\",\"name\":\"$who\",\"role\":\"staff\"}" >"$WORK/invited"
  must_work "identity.invite $who" "$WORK/invited"
done

say "race 1 of 2: $WRITERS people come back with one sign-in's state at once"
call 18432 "" auth.single_sign_on_start '{}' >"$WORK/start"
must_work auth.single_sign_on_start "$WORK/start"
back=$(provider_return ayse@example.com subject-ayse <"$WORK/start")
contexts=()
for _ in $(seq 1 "$WRITERS"); do contexts+=("$back"); done
race "$WORK/same-state" "${contexts[@]}"
read -r landed refused < <(tally "$WORK/same-state")
echo "signed in: $landed, refused: $refused"
[ "$landed" -eq 1 ] || fail "$landed sessions from one state; exactly one may"
[ "$refused" -eq $((WRITERS - 1)) ] || fail "$refused refusals, expected $((WRITERS - 1))"
sessions=$(sql "SELECT count() AS n FROM session WHERE kind = 'person' AND user.email = 'ayse@example.com' GROUP ALL;" | one_number n)
[ "$sessions" = 1 ] || fail "the database holds $sessions sessions for Ayse"

say "race 2 of 2: $WRITERS subjects claim one account at once"
contexts=()
for n in $(seq 1 "$WRITERS"); do
  call $((18431 + n % 2)) "" auth.single_sign_on_start '{}' >"$WORK/start"
  must_work "auth.single_sign_on_start $n" "$WORK/start"
  contexts+=("$(provider_return mert@example.com "subject-$n" <"$WORK/start")")
done
race "$WORK/one-account" "${contexts[@]}"
read -r landed refused < <(tally "$WORK/one-account")
echo "signed in: $landed, refused: $refused"
[ "$landed" -eq 1 ] || fail "$landed subjects opened one account; exactly one may"
bound=$(sql "SELECT count() AS n FROM sso_binding WHERE user.email = 'mert@example.com' GROUP ALL;" | one_number n)
[ "$bound" = 1 ] || fail "the account is bound $bound times"

say "the chain is whole"
chain=$(xl admin audit --tenant acme)
echo "$chain"
[[ "$chain" == *"whole: "* ]] || fail "the chain is not whole"
if grep -h "AUDIT NOT WRITTEN\|panicked" "$WORK"/serve-*.log; then fail "see above"; fi
say "passed"
