#!/usr/bin/env bash
# The dev database's settings, read from .env: git ignores that file, and
# `just db` writes the database's password into it the first time it starts the
# database. Sourced by a recipe (`source scripts/dev-env.sh`), or run in front
# of a command (`scripts/dev-env.sh cargo run …`).
#
# What the caller already set wins, and a caller who names a database of their
# own brings its user and password with it: `XLARGE_DB=mem:// just dev` stays
# in memory and signs in to nothing.

dev_env_file="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/.env"
if [ -f "$dev_env_file" ]; then
  dev_env_named_db=${XLARGE_DB+yes}
  while IFS='=' read -r key value || [ -n "$key" ]; do
    case "$key" in '' | \#* | *[!A-Za-z0-9_]*) continue ;; esac
    [ -n "${!key+x}" ] && continue
    case "$key" in
      XLARGE_DB_USER | XLARGE_DB_PASS) [ -n "$dev_env_named_db" ] && continue ;;
    esac
    export "$key=$value"
  done <"$dev_env_file"
fi

if [ "${BASH_SOURCE[0]}" = "$0" ]; then exec "$@"; fi
