#!/usr/bin/env bash
# Code and comments are English (AGENTS.md section 6). Turkish belongs in
# the maintainer's private notes and in the i18n dictionaries, which are data rather than code.
#
# The previous system compiled 2,528 Turkish string literals into three crates,
# so its API answered every caller in Turkish whatever language they asked in,
# and the repository could not be published. This is that mistake, made
# impossible to commit.
#
# **One waiver, and it has to say why.** Some Turkish text in this repository is
# not a label somebody forgot to translate: it is the thing being measured. A
# test that proves `İSTANBUL` and `istanbul` are one SKU has to contain both
# words, and a schema that folds the Turkish dotted and dotless I has to name
# them. Without a waiver those rules could not be written down at all, and the
# product is for Turkish businesses first.
#
# So a line is forgiven when a comment above it says:
#
#     // turkish-on-purpose: <why this particular text has to be here>
#
# `//`, `--` or `#`, whichever the file uses.
#
# **What it covers:** the run of lines under it, down to the first blank line. A
# rule about two spellings of a letter takes two lines to state, and a waiver
# that covered exactly one line would have to be repeated for each — which is
# how a marker stops being read and starts being pasted. A blank line ends it,
# so the waiver cannot quietly grow to cover a whole file.
#
# **What it is:** the reason may run over several comment lines; the marker has
# to be on one of them.
#
# The reason is the point, exactly as with `// bounded:` in a test loop: it is
# what makes somebody stop and look rather than reach for the marker out of
# habit. A marker with nothing after it is not a waiver.
set -uo pipefail

# Each letter whole, not a bracket of them: in the C locale a bracket matches
# single bytes, and the second byte of Ö is the second byte of ▲ (spec 213, 1D).
TURKISH='ç|ğ|ı|ö|ş|ü|Ç|Ğ|İ|Ö|Ş|Ü'
MARKER='(//|--|#)[[:space:]]*turkish-on-purpose:[[:space:]]*[^[:space:]]'

status=0
for file in "$@"; do
  case "$file" in
    */i18n/*) continue ;;
  esac
  offending=""
  while IFS= read -r number; do
    [ -z "$number" ] && continue
    waived=0
    above=$((number - 1))
    # Walk up out of the run of code this line belongs to, then up through the
    # comment block that introduces it. A blank line ends the run, which is what
    # keeps a waiver from quietly covering a whole file.
    while [ "$above" -ge 1 ]; do
      line=$(printf '%s' "$(sed -n "${above}p" "$file")" | sed 's/^[[:space:]]*//')
      case "$line" in
        "") break ;;
        //*|--*|\#*|\**)
          if printf '%s' "$line" | grep -Eq "$MARKER"; then
            waived=1
            break
          fi
          ;;
        *) ;;
      esac
      above=$((above - 1))
    done
    [ "$waived" -eq 1 ] && continue
    offending="${offending}${number}: $(sed -n "${number}p" "$file")"$'\n'
  done < <(grep -nE "$TURKISH" "$file" 2>/dev/null | cut -d: -f1)

  if [ -n "$offending" ]; then
    echo "$file: Turkish text in source. User-visible text goes in an i18n dictionary."
    echo "  If this particular text is the thing being measured, put a reason above"
    echo "  the block it is in: // turkish-on-purpose: <why>"
    printf '%s' "$offending" | head -5
    status=1
  fi
done
exit $status
