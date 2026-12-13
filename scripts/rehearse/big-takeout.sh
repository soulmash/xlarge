#!/usr/bin/env bash
# A takeout of a workspace with 120 MB of files, taken out and put back, and
# the most memory each took (spec 012). The nightly takeout runs in 512 MiB
# (2026-10-27; it was 256, and that day a 40 MB takeout was killed at 251 MB).
# Before spec 012 the whole takeout was one string, every file in it about three
# times over, and 63 MB of files peaked at 211 MB.
#
#   STORAGE=surrealkv PROFILE=release just rehearse big-takeout
#
# measures what a deployed machine does, and the two numbers go into
# spec 012 (a private design note) with the machine and the date.
#
# The files go in through the door, the way a person's upload does, and the
# takeout and the restore run as the command line an operator runs.
source "$(dirname "$0")/common.sh"

FILES=${FILES:-12}
FILE_MB=${FILE_MB:-10}
# Still the rehearsal's bar, not the container. The measured takeouts were
# 43 MB out and 65 MB back, and a run that holds 256 MB has something else
# wrong with it.
CEILING_MB=${CEILING_MB:-256}
PORT=${PORT:-18131}

# The most a command held at once, in MB: `time -l` on a Mac says it in bytes,
# GNU `time -v` in kilobytes.
peak_mb() {
  local out=$WORK/time.out
  if /usr/bin/time -l true >/dev/null 2>&1; then
    /usr/bin/time -l "$@" 2>"$out" >/dev/null || { cat "$out" >&2; return 1; }
    awk '/maximum resident set size/ { printf "%d\n", $1 / 1048576 }' "$out"
  else
    /usr/bin/time -v "$@" 2>"$out" >/dev/null || { cat "$out" >&2; return 1; }
    awk -F: '/Maximum resident set size/ { printf "%d\n", $2 / 1024 }' "$out"
  fi
}

build
start_database
workspace acme
serve acme "$PORT"
TOKEN=$(sign_in "$PORT")
[ -n "$TOKEN" ] || fail "sign in"

say "$FILES files of $FILE_MB MB through the door"
for n in $(seq 1 "$FILES"); do
  # Bytes that do not compress, as a scan does not, behind the header a PDF
  # starts with: the door keeps a file for what its first bytes say it is
  # (spec 021), and random bytes alone are nothing it keeps.
  { printf '%%PDF-1.7\n'; head -c $((FILE_MB * 1048576)) /dev/urandom; } >"$WORK/scan.pdf"
  status=$(curl -s -o "$WORK/upload" -w '%{http_code}' -X POST "http://127.0.0.1:$PORT/api/v1/files" \
    -H "authorization: Bearer $TOKEN" -H 'content-type: application/pdf' \
    -H "x-file-name: scan-$n.pdf" --data-binary @"$WORK/scan.pdf")
  [ "$status" = 200 ] || fail "upload $n: $status $(cat "$WORK/upload")"
done
rm -f "$WORK/scan.pdf"
held=$(du -sm "$XLARGE_FILES/tenants/acme" | cut -f1)
echo "the workspace holds $held MB of files"

say "taken out"
out_mb=$(peak_mb "$BIN" --db "$DB" admin tenant export --tenant acme --out "$WORK/acme.xlarge") ||
  fail "export"
lines=$(wc -l <"$WORK/acme.xlarge" | tr -d ' ')
echo "$(du -m "$WORK/acme.xlarge" | cut -f1) MB written in $lines lines, holding at most $out_mb MB"
[ "$lines" = $((FILES + 1)) ] || fail "a first line and one line for each file, not $lines"

say "put back"
in_mb=$(peak_mb "$BIN" --db "$DB" admin tenant import --tenant acme_back --file "$WORK/acme.xlarge") ||
  fail "import"
back=$(find "$XLARGE_FILES/tenants/acme_back" -type f | wc -l | tr -d ' ')
echo "$back files put back, holding at most $in_mb MB"
[ "$back" = "$FILES" ] || fail "$back of $FILES files came back"
# Each side summed file by file and sorted: the keys are new ids, so the order
# of the files is not the same on both sides.
original=$(find "$XLARGE_FILES/tenants/acme" -type f -exec shasum {} + | cut -d' ' -f1 | sort | shasum)
restored=$(find "$XLARGE_FILES/tenants/acme_back" -type f -exec shasum {} + | cut -d' ' -f1 | sort | shasum)
[ "$original" = "$restored" ] || fail "the files put back are not the files taken out"

say "$held MB of files: out in $out_mb MB, back in $in_mb MB, under $CEILING_MB MB"
[ "$out_mb" -lt "$CEILING_MB" ] || fail "the takeout held $out_mb MB"
[ "$in_mb" -lt "$CEILING_MB" ] || fail "the restore held $in_mb MB"
say "passed"
