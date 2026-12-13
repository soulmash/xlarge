#!/usr/bin/env bash
# The assistant's instructions (spec 095): eight owners writing a new
# version at once, all at the version they read, over two servers on one real
# database.
#
# The rule: each version follows the one before, once; a version written at
# an older one is refused. The guard: the version read is checked in the
# transaction that writes the next number, and the number is unique, so two
# writers at once write one row's key and the second is retried after the
# first, reading what the first left.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000

build
start_database
workspace acme
serve acme 18321
serve acme 18322
TOKEN=$(sign_in 18321)
[ -n "$TOKEN" ] || fail "sign in"

versions() {
  sql "RETURN [count(SELECT VALUE number FROM agent_instructions), math::max(SELECT VALUE number FROM agent_instructions) ?? 0];" |
    python3 -c 'import json,sys
found = json.load(sys.stdin)
while isinstance(found, list) and len(found) == 1: found = found[0]
print("%s %s" % (found[0], found[1]))'
}

say "$ROUNDS rounds: eight new versions at once, at the version read"
for round in $(seq 1 "$ROUNDS"); do
  read -r before _ <<<"$(versions)"
  pids=()
  for n in 1 2 3 4 5 6 7 8; do
    port=$((18321 + n % 2))
    (call "$port" "$TOKEN" agents.set_instructions \
      "{\"text\":\"Round $round, owner $n\",\"version\":$before}" >"$WORK/write-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  written=0
  for n in 1 2 3 4 5 6 7 8; do
    case "$(tail -1 "$WORK/write-$n")" in
      200) written=$((written + 1)) ;;
      400 | 409) grep -qE '"(agents\.instructions_moved|db\.conflict)"' "$WORK/write-$n" ||
        fail "round $round, owner $n was refused with something else: $(head -1 "$WORK/write-$n")" ;;
      *) fail "round $round, owner $n was answered $(tail -1 "$WORK/write-$n"): $(head -1 "$WORK/write-$n")" ;;
    esac
  done
  read -r count most <<<"$(versions)"
  [ "$written" = 1 ] && [ "$count" = $((before + 1)) ] && [ "$most" = "$count" ] ||
    fail "round $round: $written written, $count versions, the last numbered $most; not 1, $((before + 1)) and $((before + 1))"
  printf '  round %s: 1 version written, 7 refused, versions 1 to %s\n' "$round" "$count"
done

say "PASSED: one version at a time, numbered one after another"
