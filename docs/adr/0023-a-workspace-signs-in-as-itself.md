# 0023 — A request signs in as the workspace it is answering for

**Status:** accepted
**Date:** 2026-09-21
**Relates to:** 0008 (one database per workspace), 0011 (one door), 0014 (how a
rule is kept in the database), 0021 (how a rule is proved here)

## Context

Every workspace is its own SurrealDB `DATABASE` inside one namespace, and a
handle is opened on exactly one of them. Nothing in the product names another
workspace's database, and `tenant_boundary.rs` scans every query body in the
source to keep it that way: a body may hold only text this code wrote, because
a batch carrying a caller's text can carry `USE DB` with it.

That scan is a rule the **code** keeps. On 2026-09-16 the measurement behind it
was made, and it is the reason this ADR exists: the user the server signs in as
is defined on the **namespace**, so `USE DB other_workspace` inside one query
stack is not refused by the database — the isolation of a workspace rested on
the product never writing that statement. One defect the scan cannot see, one
new query helper that forgets, and a workspace reads another.

## Decision

**Every workspace's database is given a user of its own, and a request is
answered through it.**

- The user is called `request` and is defined inside the workspace's database
  with `ROLES EDITOR`.
- `Db::tenant()` — what a request, a job and every module action gets — signs
  in as that user. `Db::tenant_as_server()` is the few places that need the
  server's own hand, and is named so that its callers say so out loud: making
  and removing a workspace's database, applying a module's schema, and writing
  a takeout back.
- Its password is **derived, never stored**: `SHA-256` over a fixed label, the
  server's own password, the namespace and the database name. Nothing new is
  kept anywhere, nothing travels, and rotating `XLARGE_DB_PASS` changes every
  workspace's password with it.
- Because of that, the user is defined again whenever a sign-in is refused: a
  database from an older build, one just put back from a takeout, or one whose
  server password has changed is healed on the spot rather than needing an
  operator who knows about any of this.
- A rule's `SELECT` signs in as one record on that same database, the alert
  reader (spec 177). The access method is named `alert`. There is no signup.
  The password is derived the same way, under the label
  `xlarge/alert-reader/v1`, and only an argon2 hash of it is stored, on
  `alert_reader`, which nobody may read. Writes, including the notification a
  rule raises, stay on the workspace user. The scanner in `surql.rs` is still
  the message when a rule is saved, and it refuses `$auth` as well.

## What this buys, measured on surrealdb 3.2.4

Signed in as a workspace's own user. Every row below is tried by
`scripts/rehearse/confined.sh` against a real server — the refusals in one loop,
the allowed ones in another — so a database upgrade that moved any of these
answers turns the rehearsal red rather than leaving the reasoning under three
call sites quietly false:

| tried | answer |
|---|---|
| read its own workspace | the rows |
| `USE DB other; SELECT …` in one stack | nothing, silently |
| `USE DB other; CREATE …` in one stack | nothing is written |
| and that `USE` moves **the session**, not one batch | so a connection that took one would read and write nothing for the rest of its life — which is why `handle.guarded` now refuses `USE` outright |
| sign in against another workspace's database | refused |
| `INFO FOR NS`, `INFO FOR ROOT` | refused |
| `REMOVE DATABASE`, its own or another's | refused |
| `DEFINE USER`, `DEFINE DATABASE` | refused |
| `DEFINE TABLE`, `EVENT`, `INDEX`, `FUNCTION`, `REMOVE EVENT` in its own | allowed |
| `DEFINE SEQUENCE` | refused — which is why schema is the server's |
| rows, transactions, the product's own functions | as before |

So the boundary is now two locks rather than one: the scan over the source, and
a database that refuses what the scan is there to prevent. What the workspace
user does **not** buy is protection from a workspace rewriting its own rules:
an editor may define and remove events on its own tables. That is the same
reach the product already has and the same one an operator with the server's
password has; it is not what this decision is about.

## Consequences

- One more sign-in per pooled connection, at open. Nothing per request.
- The workspace's session, the server's where something needs it, and one
  alert session when a rule runs. One of each per workspace. The alert session
  is signed in when it opens, for 12 hours. In memory, where the server never
  signs in at all, there is one connection as before, because two connections
  to `mem://` are two datastores and would be two workspaces.
- `DEFINE USER` does not take a bound parameter (a parse error, measured), so
  the one statement that defines this user writes the derived hex into its
  body. It is named in `WRITTEN_BY_THE_CODE` with that reason.
- A takeout put back through `xlarge-server admin tenant restore` carries no user of
  its own; the first request defines one.
- A body sent through `handle.guarded` may not say `USE`. The scan over the
  source already meant none of ours does; this is the second lock on the one
  statement that, on a pooled connection, does not end with the request.
- **Not done here:** a user per person or per role. The product's own door
  decides who may do what (ADR 0011), and a database user per person would put
  that decision in two places.

## How it is proved

`scripts/rehearse/confined.sh`, in `just rehearse all`: it works the password
out for itself the way the server does — so a derivation that changes on one
side and not the other fails the rehearsal — signs in as the workspace's user
and, separately, as the alert reader over HTTP (the sql command has no record
access), checks that the reader can read a business table, reads no private
row, writes nothing and opens at most one extra connection, and prints the
database's memory delta without treating the 0.25 MiB estimate as a gate. It
tries every way out above **and every statement the table says it may still
make**, shows that a `USE` moves the session rather than one batch, and then
proves the product still answers through it, that a workspace whose user was
removed is served anyway, and that granting a module still applies a schema
carrying a `DEFINE SEQUENCE` — the one path this decision broke for half a day
(found by an independent review the same evening, `main.rs`'s entitlement
grant, which was still applying schema as the workspace's own user).
