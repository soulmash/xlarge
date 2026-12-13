#!/usr/bin/env bash
# The browser tests, against the client built for release and served by the
# binary alone, the way the image serves it. Nothing from the development
# server is involved. Playwright starts the binary itself, with every setting
# the walks need (`playwright.config.ts`), told by `XLARGE_E2E_WEB` to serve
# this build: a server started here fell behind those settings, and the door
# turned most walks away as one caller (found 2026-10-14, spec 137).
source "$(dirname "$0")/common.sh"

(cd "$ROOT/src/apps/web" && npm run build >/dev/null) || fail "the client did not build"
# An in-memory database has nobody to sign in as, so the credentials the other
# rehearsals use are not handed to this server.
(cd "$ROOT/src/apps/web" &&
  env -u XLARGE_DB_USER -u XLARGE_DB_PASS \
    XLARGE_E2E_PORT=18131 XLARGE_E2E_MODEL_PORT=18132 XLARGE_E2E_COMPANY_PORT=18133 \
    XLARGE_E2E_WEB="$ROOT/src/apps/web/dist" npx playwright test ${PLAYWRIGHT_ARGS:-}) ||
  fail "browser tests"
say "passed"
