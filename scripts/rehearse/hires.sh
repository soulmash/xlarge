#!/usr/bin/env bash
# Recruitment (spec 119): an applicant hired eight times at once, then eight
# applicants hired at once for an opening of one, over two servers on one real
# database.
#
# The rules: an applicant is hired once, into one staff card; an opening is
# never filled past what it sought. The guards: the applicant's own row,
# marked hiring at the version read, and the opening's row, a seat taken where
# one is free, both in the transaction before the card is made; two at once
# meet on one key and the second finds it taken.
STORAGE="${STORAGE:-surrealkv}"
source "$(dirname "$0")/common.sh"
ROUNDS=${ROUNDS:-3}
export XLARGE_RATE_PER_MINUTE=100000

build
start_database
workspace acme
serve acme 18601
serve acme 18602
TOKEN=$(sign_in 18601)
[ -n "$TOKEN" ] || fail "sign in"

field_of() { head -1 | python3 -c "import json,sys; print(json.load(sys.stdin).get('$1', ''))"; }
cards_named() {
  sql "SELECT count() AS n FROM employees WHERE string::starts_with(name, '$1') GROUP ALL;" | one_number n
}

# An opening of one, and an applicant for it brought to the last stage.
an_opening() {
  call 18601 "$TOKEN" recruitment.create_opening "{\"title\":\"$1\",\"sought\":1}" | field_of id
}
at_the_last_stage() {
  local made id version
  made=$(call 18601 "$TOKEN" recruitment.add_applicant "{\"opening\":\"$1\",\"name\":\"$2\"}")
  id=$(printf '%s' "$made" | field_of id)
  version=$(printf '%s' "$made" | field_of version)
  [ -n "$id" ] || fail "no applicant $2: $made"
  for _ in 1 2 3; do
    made=$(call 18601 "$TOKEN" recruitment.advance "{\"id\":\"$id\",\"version\":$version}")
    version=$(printf '%s' "$made" | field_of version)
  done
  printf '%s %s\n' "$id" "$version"
}

# Eight hires at once, each its own applicant and version; one may pass.
hires_at_once() {
  local round=$1
  shift
  local pids=() n=0
  for pair in "$@"; do
    n=$((n + 1))
    set -- $pair
    port=$((18601 + n % 2))
    (call "$port" "$TOKEN" recruitment.hire "{\"id\":\"$1\",\"version\":$2}" >"$WORK/hire-$n") &
    pids+=($!)
  done
  for pid in "${pids[@]}"; do wait "$pid"; done
  hired=0
  for m in $(seq 1 "$n"); do
    case "$(tail -1 "$WORK/hire-$m")" in
      200) hired=$((hired + 1)) ;;
      400 | 409) grep -qE '"(recruitment\.(stale|filled|cannot_hire|opening_closed)|db\.conflict)"' "$WORK/hire-$m" ||
        fail "round $round, hire $m was refused with something else: $(head -1 "$WORK/hire-$m")" ;;
      *) fail "round $round, hire $m was answered $(tail -1 "$WORK/hire-$m"): $(head -1 "$WORK/hire-$m")" ;;
    esac
  done
  [ "$hired" = 1 ] || fail "round $round: $hired of $n hires passed, not one"
}

say "$ROUNDS rounds: one applicant hired eight times at once, then eight for a seat of one"
for round in $(seq 1 "$ROUNDS"); do
  opening=$(an_opening "Same $round")
  pair=$(at_the_last_stage "$opening" "Same$round person")
  pairs=()
  for _ in 1 2 3 4 5 6 7 8; do pairs+=("$pair"); done
  hires_at_once "$round" "${pairs[@]}"
  cards=$(cards_named "Same$round ")
  [ "$cards" = 1 ] || fail "round $round: $cards staff cards for one applicant"

  opening=$(an_opening "Seat $round")
  pairs=()
  for n in 1 2 3 4 5 6 7 8; do pairs+=("$(at_the_last_stage "$opening" "Seat$round person $n")"); done
  hires_at_once "$round" "${pairs[@]}"
  cards=$(cards_named "Seat$round ")
  [ "$cards" = 1 ] || fail "round $round: $cards staff cards for a seat of one"
  state=$(call 18601 "$TOKEN" recruitment.opening "{\"id\":\"$opening\"}" | field_of state)
  [ "$state" = closed ] || fail "round $round: the opening is $state, not closed"
  printf '  round %s: one card of eight hires, twice; the opening closed\n' "$round"
done

say "PASSED: an applicant is hired once and an opening never filled past its seats"
