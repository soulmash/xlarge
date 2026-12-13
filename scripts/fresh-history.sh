#!/usr/bin/env bash
# The fresh-history copy of this repository (spec 209): the tree at
# <revision> as one commit in a new repository, proven clean before anybody
# publishes it.
#
#   scripts/fresh-history.sh <revision> <out-dir> [message]
#
# <revision> is a tag, a branch or a commit id, full or short. It is resolved
# once, at the start, to a full commit id, and only that id is read after: a
# branch that moves during the run changes nothing.
#
# The new commit's message is [message], when it is given and not blank. Else
# it is "xlarge <tag>" when <revision> is the name of a version tag (vX.Y.Z,
# with or without a pre-release part), and "xlarge: the source, as first
# published" for everything else: a branch's name, another tag's name or a
# commit id of this repository never reaches the new commit by itself.
#
# 1. Exports the tree at <revision> (git archive: tracked files only) into
#    <out-dir>/repo, without the private paths below, and commits it once, on
#    the branch main, with the neutral author and committer below and the
#    message above. Nothing comes from this machine's git config: no name, no
#    e-mail, no signing key, no branch name, no hook. Then
#    scripts/check-export-links.sh reads the commit: no private path in it, no
#    file pointing a reader into one, and no relative Markdown link to a file
#    that is not there.
# 2. Runs gitleaks over it: the one commit (gitleaks git) and the tree
#    (gitleaks dir).
# 3. Clones it with --no-local into <out-dir>/clone and runs
#    just contributor-check there, as a newcomer would.
# 4. Runs just public-scan HEAD in the clone, so the scan judges the exported
#    commit, not the source repository. It needs XLARGE_PUBLIC_SCAN_TERMS, the
#    private terms file, as the scan always does; the script asks for it
#    before anything is written.
#
# It stops at the first failure with one line naming the step. It refuses a
# non-empty <out-dir>, an <out-dir> inside this repository, a revision that
# names no commit or starts with a dash, and a missing tool. Publishing is the
# maintainer's act: this script sends nothing anywhere and leaves the new
# repository without any remote.
#
# **Every GIT_* variable is cleared first.** A git hook runs with GIT_DIR and
# GIT_INDEX_FILE pointing at the repository being committed to; a git init that
# inherits them re-initialises that repository instead of making a new one.
# That happened on 2026-11-26, when a test of this script ran inside the
# pre-commit hook and set core.bare=true in the real repository's .git/config.
#
# XLARGE_FRESH_HISTORY_EXPORT_ONLY=1 skips gitleaks, just contributor-check
# and just public-scan (steps 2, the check in 3, and 4), and does not ask for
# their tools or the terms file. The tests of
# src/release/tests/fresh_history.rs use it; the real run never does.
set -euo pipefail

say() {
  echo "fresh history: $*"
}

fail() {
  say "$*" >&2
  exit 1
}

# Clear every GIT_* variable before git is run at all.
while IFS= read -r name; do
  case "$name" in
    GIT_*) unset "$name" ;;
  esac
done < <(compgen -e)
# And no config but the repository's own: not the system's, not this user's.
export GIT_CONFIG_NOSYSTEM=1
export GIT_CONFIG_GLOBAL=/dev/null

# The paths that stay private; the header of scripts/check-export-links.sh says
# why. The export leaves them out, and the link check fails if one is still
# there or an exported file points at one. Each is a git pathspec; a dot is
# written [.] so that this line is no pointer itself.
PRIVATE_PATHS=(docs/specs 'docs/roadmap[.]md' 'docs/going-public[.]md' 'docs/*-comparison[.]md')

NEUTRAL_NAME="xlarge"
NEUTRAL_EMAIL="release@xlarge.invalid"
NEUTRAL_MESSAGE="xlarge: the source, as first published"

if [ "$#" -lt 2 ] || [ "$#" -gt 3 ] || [ -z "$1" ] || [ -z "$2" ]; then
  fail "usage: scripts/fresh-history.sh <revision> <out-dir> [message]"
fi
revision="$1"
out="$2"
message="${3:-}"
case "$revision" in
  -*) fail "$revision starts with a dash. Give a tag, a branch or a commit id." ;;
esac
export_only="${XLARGE_FRESH_HISTORY_EXPORT_ONLY:-0}"

# The tools, each missing one named before anything is written.
command -v git >/dev/null 2>&1 || fail "git is missing. Install it from https://git-scm.com/downloads."
command -v tar >/dev/null 2>&1 || fail "tar is missing. It comes with macOS and every Linux."
gitleaks=""
if [ "$export_only" != 1 ]; then
  if command -v gitleaks >/dev/null 2>&1; then
    gitleaks="$(command -v gitleaks)"
  else
    # The one prek installed for the secret-scan hook, if there is one.
    prek_home="${PREK_HOME:-${XDG_CACHE_HOME:-$HOME/.cache}/prek}"
    for candidate in "$prek_home"/hooks/*/bin/gitleaks; do
      if [ -x "$candidate" ]; then
        gitleaks="$candidate"
        break
      fi
    done
  fi
  [ -n "$gitleaks" ] || fail "gitleaks is missing. Install it from https://github.com/gitleaks/gitleaks#installing."
  command -v just >/dev/null 2>&1 || fail "just is missing. Install it from https://just.systems."
  # The public scan runs in the clone, from another folder: the terms file is
  # made absolute here, and a missing one stops the run before anything is
  # written.
  terms="${XLARGE_PUBLIC_SCAN_TERMS:-}"
  [ -n "$terms" ] || fail "XLARGE_PUBLIC_SCAN_TERMS is not set. just public-scan needs the private terms file."
  [ -f "$terms" ] || fail "XLARGE_PUBLIC_SCAN_TERMS names $terms, which is not a file."
  terms="$(cd "$(dirname "$terms")" && pwd -P)/$(basename "$terms")"
  export XLARGE_PUBLIC_SCAN_TERMS="$terms"
fi

repo="$(git rev-parse --show-toplevel 2>/dev/null)" || fail "run it inside the repository to export."
repo="$(cd "$repo" && pwd -P)"
links="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)/check-export-links.sh"
[ -x "$links" ] || fail "$links is missing; it is the link check of the export."

# The one reading of the revision: everything below uses this id.
source_commit="$(git -C "$repo" rev-parse -q --verify "$revision^{commit}")" \
  || fail "$revision names no commit in $repo."
# git also reads ^name, which is everything but that commit.
[[ "$source_commit" =~ ^[0-9a-f]+$ ]] || fail "$revision names no commit in $repo."

if ! [[ "$message" =~ [^[:space:]] ]]; then
  message="$NEUTRAL_MESSAGE"
  if [[ "$revision" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] \
    && [ "$(git -C "$repo" rev-parse -q --verify "refs/tags/$revision^{commit}")" = "$source_commit" ]; then
    message="xlarge $revision"
  fi
fi

# The tree at the revision without the private paths: what the new commit must
# hold. Made in a throwaway index, so the repository's own index is not touched.
# --force: that index holds the revision's files, and git rm refuses an entry
# that differs from both HEAD and the working tree, as a private file changed
# since the revision does; with --cached it only drops the entry and touches no
# file.
public_tree() {
  index="$(mktemp)"
  GIT_INDEX_FILE="$index" git -C "$repo" read-tree "$source_commit" \
    && GIT_INDEX_FILE="$index" git -C "$repo" rm -r -q --cached --force --ignore-unmatch -- "${PRIVATE_PATHS[@]}" >/dev/null \
    && GIT_INDEX_FILE="$index" git -C "$repo" write-tree
  status=$?
  rm -f "$index"
  return "$status"
}
source_tree="$(public_tree)" || fail "the tree at $revision without the private paths could not be made."
# The source commit's date, in UTC: the new commit then says when the code is
# from, and the same revision and message always give the same commit.
source_date="$(TZ=UTC git -C "$repo" log -1 --date=iso-strict-local --format=%cd "$source_commit")"

if [ -e "$out" ] && [ ! -d "$out" ]; then
  fail "$out is a file, not a folder."
fi
if [ -d "$out" ] && [ -n "$(ls -A "$out")" ]; then
  fail "$out is not empty. Give a new or empty folder."
fi
created=0
if [ ! -d "$out" ]; then
  mkdir -p "$out" || fail "could not make $out."
  created=1
fi
out="$(cd "$out" && pwd -P)"
case "$out/" in
  "$repo"/*)
    [ "$created" -eq 1 ] && rmdir "$out"
    fail "$out is inside the repository. Give a folder outside $repo."
    ;;
esac

new="$out/repo"
clone="$out/clone"

step() {
  what="$1"
  shift
  "$@" || fail "$what failed."
}

say "1/4 the tree at $revision, as one commit in $new"
mkdir "$new"
export_tree() {
  git -C "$repo" archive --format=tar "$source_commit" -- . "${PRIVATE_PATHS[@]/#/:(exclude)}" | tar -x -C "$new"
}
step "the export (git archive $revision)" export_tree
# The branch is named here: CI runs on main, and git's own default may be master.
step "git init" git init -q --initial-branch=main "$new"
# Paranoia, after what a stray GIT_DIR once did: the new repository's git folder
# is its own, not another repository's.
[ "$(cd "$(git -C "$new" rev-parse --absolute-git-dir)" && pwd -P)" = "$new/.git" ] \
  || fail "git init did not make $new/.git; stopping before anything is committed."
# --force: a tracked file that the tree's own .gitignore matches is still in
# the revision, so it is in the commit.
step "git add" git -C "$new" add --all --force .
step "the commit" env \
  GIT_AUTHOR_NAME="$NEUTRAL_NAME" GIT_AUTHOR_EMAIL="$NEUTRAL_EMAIL" GIT_AUTHOR_DATE="$source_date" \
  GIT_COMMITTER_NAME="$NEUTRAL_NAME" GIT_COMMITTER_EMAIL="$NEUTRAL_EMAIL" GIT_COMMITTER_DATE="$source_date" \
  git -C "$new" -c commit.gpgsign=false -c core.hooksPath=/dev/null \
  commit -q --no-verify --allow-empty-message -m "$message"
[ "$(git -C "$new" rev-parse 'HEAD^{tree}')" = "$source_tree" ] \
  || fail "the comparison of trees failed: the new commit's tree is not the tree at $revision without ${PRIVATE_PATHS[*]}."
[ "$(git -C "$new" rev-list --count HEAD)" = 1 ] || fail "the count of commits failed: there is more than one."
[ -z "$(git -C "$new" ls-files -- "${PRIVATE_PATHS[@]}")" ] \
  || fail "the private paths check failed: ${PRIVATE_PATHS[*]} is in the export."
commit="$(git -C "$new" rev-parse --short HEAD)"
say "  one commit, $commit, by $NEUTRAL_NAME <$NEUTRAL_EMAIL>, the tree of $revision without ${PRIVATE_PATHS[*]}"
step "the link check of the export" "$links" "$new"

if [ "$export_only" = 1 ]; then
  say "2/4 gitleaks skipped (XLARGE_FRESH_HISTORY_EXPORT_ONLY=1)"
else
  say "2/4 gitleaks, on the commit and on the tree"
  # A gitleaks that read nothing also exits 0 (it did in this sandbox on
  # 2026-11-27). The commit count it reports is compared with the one commit
  # the export made: zero commits, or a count of some other history, is a
  # failure, not a quiet pass.
  scan_commit() {
    want="$(git -C "$new" rev-list --count HEAD)"
    output="$("$gitleaks" git --no-banner --redact "$new" 2>&1)" || {
      printf "%s\n" "$output"
      say "gitleaks on the commit failed."
      return 1
    }
    printf "%s\n" "$output"
    # gitleaks colours its log even into a pipe (8.x did on 2026-12-11), so a
    # count of "ESC[1m1" is read without its colour codes first.
    scanned="$(printf "%s\n" "$output" | awk '{ gsub(/\033\[[0-9;]*m/, "") } $0 ~ /commits? scanned/ { for (i = 1; i < NF; i++) if ($i ~ /^[0-9]+$/ && $(i + 1) ~ /^commits?$/) { print $i; exit } }')"
    if [ -z "${scanned:-}" ]; then
      say "gitleaks did not say how many commits it read; a silent scan is not a pass."
      return 1
    fi
    if [ "$scanned" -le 0 ]; then
      say "gitleaks read 0 commits; there was nothing to scan, so the gate cannot pass."
      return 1
    fi
    if [ "$scanned" -ne "$want" ]; then
      say "gitleaks read $scanned commits, but $new has $want; the gate looked at the wrong history."
      return 1
    fi
  }
  step "gitleaks on the commit" scan_commit
  step "gitleaks on the tree" "$gitleaks" dir --no-banner --redact "$new"
fi

say "3/4 a clone of it, and just contributor-check there"
step "the clone" git clone -q --no-local "$new" "$clone"
if [ "$export_only" = 1 ]; then
  say "  just contributor-check skipped (XLARGE_FRESH_HISTORY_EXPORT_ONLY=1)"
  say "4/4 just public-scan skipped (XLARGE_FRESH_HISTORY_EXPORT_ONLY=1)"
  say "done: $new holds one commit, $commit; its clone is in $clone."
else
  check_clone() {
    (cd "$clone" && just contributor-check)
  }
  step "just contributor-check in the clone" check_clone
  say "4/4 just public-scan on the exported commit, in the clone"
  scan_clone() {
    (cd "$clone" && just public-scan HEAD)
  }
  step "just public-scan in the clone" scan_clone
  say "done: $new holds one commit, $commit; gitleaks found nothing, its clone passed just contributor-check, and just public-scan found nothing in it."
fi
