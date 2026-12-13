# 0012 — A screen is not an action, and a takeout is one file

**Status:** accepted
**Date:** 2026-09-15

## Context

Two things were decided in phase 1 because a test asked a question nobody had
asked before. Both are small; both would have been expensive to change later.

**The first.** In phase 0, opening a screen was an action like any other, sent
to the same endpoint, and a screen and an action could share a name.
`partners.list` was both. A test asked for the rows and was handed a table to
draw. That would have reached the agent's tool list as a screen pretending to be
data.

**The second.** A workspace's export was a SurrealQL dump, and files were kept
outside the database. A dump carries rows and knows nothing about bytes, so the
takeout was true only for workspaces with no attachments.

## Decision

**A screen is opened by `screen:<name>`; an action is called by its own name.**
They answer different things: an action answers with data an agent or a script
can use, a screen answers with messages a client can draw. Opening a screen is
still an action, and it still goes through the same door with the same session,
the same entitlement and the same permission as the action behind it.

**A screen is refused where its action would be** — added 2026-09-21, after the
phase-2 audit found the sentence above was true only of screens that read
something. A screen with a `[query]` needed a session to run it and was refused
with it; a screen with nothing to read needed nobody, so thirteen forms in the
build — the invite form with its list of roles, the stocktake adjustment, every
module's form — were drawn for a caller with no token at all, and for a
workspace that was never granted that module. Now a screen that is not one of
the two named pre-session screens (`auth.sign-in`, `auth.sign-in-with-code`)
requires a context, and every action a surface submits is put through the same
entitlement and permission check `Registry::call` would make for it. The list of
two is written out, not inferred from "it has no query": the second kind of
screen was public because of how the code was shaped, and that is exactly what
an explicit list prevents.

**A takeout is one file.** An envelope holding the rows as SurrealQL and the
bytes beside them, base64 encoded. A takeout that arrives in pieces is one
somebody loses half of. Restoring it re-keys every file under the new
workspace's own prefix, so two copies of a workspace never share a byte, and the
row that mentions a file is pointed at its new key in the same pass. **A key
that does not sit under the takeout's own prefix refuses the whole file**
(2026-09-21): a takeout whose `files[]` had been edited to name another
workspace's key used to be written at that key, over bytes the product promises
to keep, and the command said it had succeeded. **A restore names a key nobody
holds**, too — `tenant.exists` — because the creator it used was the idempotent
one, and typing a live workspace's name replayed somebody else's rows, owner
account and all, into a workspace that was still serving.

**The one file is lines** (spec 012, 2026-09-30). Until then it was one JSON
document, built whole in memory with every file in it about three times over:
63 MB of files peaked at 211 MB, and the nightly takeout ran in 256 MiB. Now
the first line says what the file is (`format: "xlarge-takeout/2"`), carries
the rows, and says how many files follow; each file is then a line of its own,
`{"key": …, "bytes": …}`, read from the store, encoded and written one after
another. A restore reads the file twice: once to check every line — each key
under the takeout's own prefix, each file's bytes readable, as many files as
the first line said — and once to write, so a takeout cut short is refused
whole (`tenant.export_not_whole`) rather than restored with half its files,
and one file at a time is ever held. A first line that is not a header is read
as the one document takeouts were before, which still restores. Every line
is read into one buffer, and a file's base64 is borrowed from it rather than
copied out: with a buffer per line the allocator counted 41 MB and the process
held 365 MB, because each line grew a new buffer of about 16 MB and a freed one
is not handed back to the machine. Measured on an Apple-silicon laptop, release build against
SurrealDB 3.3.0 on disk (`STORAGE=surrealkv PROFILE=release just rehearse
big-takeout`, 2026-09-30): 120 MB of files leave in a process that holds at
most 43 MB and come back in one that holds at most 65 MB. A counting allocator
checks the same on every commit (`takeout_memory.rs`: 20 MB and 29 MB).

**The rows are written as they arrive** (2026-10-27). The nightly takeout of
workspace `yerly` was killed at 12:14 UTC. The file was about 40 MB and had
grown about 3 MB a day — 34.2 MB, 37.0 MB and 39.8 MB on the three days before
— and the kernel killed the process at 251 MB, the whole of the 256 MiB the
container was allowed. The export arrives in pieces. What held it was this
program: every piece was read into one buffer, and the three passes that drop
the database user, drop the tables a takeout does not carry and move each index
to the end each copied that buffer. `code_only` holds its text as a vector of
characters, four bytes each, so the copies came to about six times the file.
The rows are now written into the first line as the pieces arrive, and only an
index statement is held until the end. `takeout_memory.rs` takes out a
workspace whose rows are larger than 64 MiB and holds less than that while it
does. A restore still reads the first line whole before it replays it, and
`safe_to_replay` still looks at that line whole: writing is bounded, and
reading the rows back is the next bound. The backup container is 512 MiB from
this date, on the app stack and the hosted stack, so a restore of a file that
size has room and the file can keep growing. The demo stack runs no backup
container.

**A takeout carries how people sign in, and that is deliberate** (decided
2026-09-21, when the phase-2 audit raised it as a leak). The
file holds `app_user` with its password hashes, and the `session` and
`login_code` rows beside them, because the promise a takeout makes is that
everything comes back: after a restore the people sign in with what they knew,
which `a_copy_is_taken_the_workspace_is_lost_and_everything_comes_back`
asserts, and there is no other way into a restored workspace. What is stripped
is the one secret that is not the workspace's own — the `DEFINE USER` of ADR
0023, whose password is derived from the server's and so reaches every other
workspace. A session token is a SHA-256 of 256 random bits and a sign-in code
lives ten minutes, so neither is a key somebody reads out of the file; an
argon2 hash is the workspace's own data, held to the same standard as the rest
of it. The file is a backup: it is written by an operator who already holds the
whole database, and it does not go to anybody.

**Deleting a workspace takes the bytes first,** because a database that is gone
cannot say which files were its own.

## Consequences

A module's surface files name screens with the prefix, and a test refuses a
button pointing at a screen by its bare name. The agent's tool list contains
actions only, which is why it can be handed to a model without explaining what
is safe to call.

The export file is no longer something `surreal import` can read. That is the
price of carrying files, and the guide in `deploy/README.md` says to restore it
with `xlarge-server admin tenant import` rather than with a database tool.

## What was considered

**Renaming screens so they cannot collide**, for example `partners.screen`.
Rejected: it works until two people choose different conventions, and it leaves
the two kinds of name looking alike in an agent's tool list.

**A separate endpoint for screens.** Rejected: a client with one way to ask for
things needs no route table, and that is the property the whole interface rests
on.

**A takeout as a folder**, with the dump and the files beside it. Simpler to
write and simpler to inspect, and worse in the only moment that matters: a
person who has lost their server has one file or several, and several is how
half of it goes missing.
