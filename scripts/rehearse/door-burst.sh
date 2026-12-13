#!/usr/bin/env bash
# A burst at the door, over two servers on one real database (spec 080;
# a security audit of 2026-10-11).
#
# The door read a caller's count before the slow password check and wrote it
# after, so two hundred wrong answers at once were all checked: in the
# console, two hundred concurrent wrong codes and none turned away. The
# account's lock and an e-mailed code's five guesses had the same shape. Each
# now counts an attempt before it checks it, and takes a right one back.
#
# - two hundred wrong passwords at once from one address: at most twenty are
#   checked, the rest turned away. Guard: the caller's row in `door_count`,
#   written by every attempt before anything is checked.
# - two hundred wrong passwords at once at one account from two hundred
#   addresses: at most fifteen are compared, and the account locks. Guard: the
#   account's row, `trying` counted before each compare (ten at once) and
#   `failed_attempts` after it (five lock it).
# - a right e-mailed code sent into two hundred wrong ones from two hundred
#   addresses: it does not get in. Guard: the code's own rows, their
#   `attempts` counted in the transaction that looks the code up.
# - twenty-five right sign-ins one after another from one address: all in,
#   because a right attempt is taken back (over-refusal fails as loudly).
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
BURST=${BURST:-200}
PASSWORD="a long enough password"

# burst <file> <action> then lines of "<address> <context json>" on stdin:
# each posted at once, alternating between the two servers, as the address
# the proxy says it is; every answer on its own line, status, tab, body.
burst() {
  local out=$1 action=$2 n=0 pids=() address context
  : >"$out"
  while read -r address context; do
    n=$((n + 1))
    port=$((18441 + n % 2))
    (
      body=$(curl -s -m 60 -w '\n%{http_code}' -X POST "http://127.0.0.1:$port/api/v1/action" \
        -H 'content-type: application/json' -H "x-real-ip: $address" \
        -d "{\"surfaceId\":\"\",\"action\":\"$action\",\"context\":$context}")
      printf '%s\t%s\n' "$(printf '%s' "$body" | tail -1)" "$(printf '%s' "$body" | head -1 | tr -d '\t')" >>"$out"
    ) &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
}

# how_many <file> <status> : the answers with that status.
how_many() { awk -F'\t' -v s="$2" '$1 == s' "$1" | wc -l | tr -d ' '; }

# one <address> <action> <context json> : one call as that address; prints
# the status.
one() {
  curl -s -m 60 -o "$WORK/one" -w '%{http_code}' -X POST "http://127.0.0.1:18441/api/v1/action" \
    -H 'content-type: application/json' -H "x-real-ip: $1" \
    -d "{\"surfaceId\":\"\",\"action\":\"$2\",\"context\":$3}"
}

build
start_database
workspace acme
for who in target coded; do
  xl admin user invite --tenant acme --email "$who@example.com" --name "$who" --role staff >/dev/null ||
    fail "invite $who"
  xl admin user password --tenant acme --email "$who@example.com" --password "$PASSWORD" >/dev/null ||
    fail "password $who"
done
serve acme 18441 --client-address-header x-real-ip --trusted-proxy 127.0.0.1
serve acme 18442 --client-address-header x-real-ip --trusted-proxy 127.0.0.1

say "$BURST wrong passwords at once from one address"
for _ in $(seq 1 "$BURST"); do
  # An address nobody has: answered as a wrong password, and no account locks.
  echo "203.0.113.9 {\"email\":\"nobody@example.com\",\"password\":\"not the password\"}"
done | burst "$WORK/one-address" auth.sign_in
checked=$(how_many "$WORK/one-address" 401)
turned=$(how_many "$WORK/one-address" 429)
echo "checked: $checked, turned away: $turned"
[ "$checked" -le 20 ] || fail "$checked wrong passwords from one address were checked; twenty may be"
[ $((checked + turned)) -eq "$BURST" ] || fail "answers that were neither: $(awk -F'\t' '$1 != 401 && $1 != 429' "$WORK/one-address" | head -3)"

say "$BURST wrong passwords at once at one account, from as many addresses"
for n in $(seq 1 "$BURST"); do
  echo "198.51.$((n / 250)).$((n % 250 + 1)) {\"email\":\"target@example.com\",\"password\":\"not the password\"}"
done | burst "$WORK/one-account" auth.sign_in
[ "$(how_many "$WORK/one-account" 200)" = 0 ] || fail "a wrong password opened a session"
read -r compared locked < <(sql "SELECT failed_attempts, locked_until != NONE AS locked FROM app_user WHERE email = 'target@example.com';" | python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list): found = found[0]
print(found["failed_attempts"], found["locked"])')
echo "compared and wrong: $compared, locked: $locked"
# The five a lock takes, and the ten compared at once (identity::AT_ONCE).
[ "$compared" -le 15 ] || fail "$compared passwords were compared; fifteen may be"
[ "$locked" = True ] || fail "the account is not locked after $BURST wrong passwords"
right=$(one 192.0.2.77 auth.sign_in "{\"email\":\"target@example.com\",\"password\":\"$PASSWORD\"}")
[ "$right" = 401 ] || fail "the right password opened a locked account: $right"

say "a right e-mailed code sent into $BURST wrong ones, from as many addresses"
code=$(xl admin user code --tenant acme --email coded@example.com | grep -oE '[0-9]{6}' | head -1)
[ -n "$code" ] || fail "no code was issued"
wrong_code=$(python3 -c "print(f'{(int(\"$code\") + 1) % 1000000:06d}')")
{
  for n in $(seq 1 "$BURST"); do
    echo "198.18.$((n / 250)).$((n % 250 + 1)) {\"email\":\"coded@example.com\",\"code\":\"$wrong_code\"}"
  done
} | burst "$WORK/one-code" auth.sign_in_with_code &
wrong=$!
sleep 0.5
right=$(one 192.0.2.78 auth.sign_in_with_code "{\"email\":\"coded@example.com\",\"code\":\"$code\"}")
wait "$wrong"
echo "the right code, sent into the burst: $right"
[ "$right" = 401 ] || fail "a right code inside a burst of wrong ones was answered $right: $(cat "$WORK/one")"
[ "$(how_many "$WORK/one-code" 200)" = 0 ] || fail "a wrong code opened a session"

say "twenty-five right sign-ins, one after another, from one address"
for n in $(seq 1 25); do
  status=$(one 203.0.113.50 auth.sign_in "{\"email\":\"owner@example.com\",\"password\":\"$PASSWORD\"}")
  [ "$status" = 200 ] || fail "right sign-in $n from one address was answered $status: $(cat "$WORK/one")"
done
echo "all twenty-five let in"

say "the chain is whole"
chain=$(xl admin audit --tenant acme)
echo "$chain"
[[ "$chain" == *"whole: "* ]] || fail "the chain is not whole"
if grep -h "AUDIT NOT WRITTEN\|panicked" "$WORK"/serve-*.log; then fail "see above"; fi
say "passed"
