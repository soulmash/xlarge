# 0011 — One door, one check, one chain

**Status:** accepted
**Date:** 2026-09-15

## Context

Phase 0 put every verb in an action registry. Phase 1 had to decide where
permission is checked, what a workspace may use at all, and how what happened is
recorded.

The previous system answers all three badly, and the numbers are the argument.
Role checks were 635 assertions at call sites, and 305 protected endpoints had
none. Audit rows were written from twelve places in three shapes with nothing
linking them, so an entry could be edited or dropped and nothing would ever say
so. What a customer had paid for was not written down anywhere a running server
could read.

## Decision

**Permission is checked inside `Registry::call`, which is the only path to a
handler.** Being covered is not something a handler opts into. A permission is
`<module>.<verb>`; the verb says how far it reaches and the module says what it
reaches into. Five roles, and a rule that fits on a page.

**A verb nobody has defined yet belongs to the owner alone.** A module that
invents `partners.publish` must not find that half the workspace already had it.
New authority is granted, never inherited by accident.

**A workspace may use a module only if a row says so.** No row means denied. The
rows live in the platform's own database, not inside the workspace: a hosted
customer owns their data and does not own the question of what they have paid
for. A self-hoster holds both and grants themselves everything with one command,
which is exactly what the community edition promises. The platform's own names
are exempt, or a workspace with no grants could not sign in to be told it has
none.

**Every write leaves a hash-linked entry.** Who, what, which workspace, what was
asked, what it looked like before where the handler said so, and what came back.
Each entry carries the hash of the one before it, the table refuses updates and
deletes, and `xlarge-server admin audit` walks the chain with no secret, so anybody
holding a copy of the database can check it. An audit trail only its owner can
verify is not one. The hash covers who as well as what: the e-mail beside an
entry and whether an agent held the token are inside it, and the command line
writes through the same registry as the machine's own principal.

**Added 2026-09-29 (spec 008): an entry names the record it is about.** Each
module declares, per write, the kind of record and the field its id is in
(`SUBJECTS`), and the registry writes both into the entry. The hash covers them
when they are there and nothing new when they are not, so every entry written
before verifies as it always did. That is what makes a record's history a
question with an answer: the chain read back by kind and id (`audit.history`),
for whoever may read the record, and the whole log (`audit.list`) for the owner
and the managers.

**With one exception, added 2026-09-21: a write that states in its own answer
that it changed nothing leaves no entry.** The scheduler drains the outbox every
fifteen seconds and evaluates the alert rules every five minutes, and both are
writes, so a workspace where nobody works was gaining about six thousand entries
a day — measured, one per pass — burying the day's real work and making
`xlarge-server admin audit` walk millions of entries to verify a year in which nothing
happened. The handler states it (`registry::unchanged`); the registry never
works it out, never reads a counter and never looks at an action's name. A
handler that claims it changed nothing *and* remembered a before-image is
contradicting itself: the entry is written anyway and the contradiction is
shouted, because an entry too many can be read and explained while a missing one
cannot be noticed at all.

**An agent goes through all of it.** The model context protocol server exposes
the same registry, so a call from an agent is entitled, permission-checked and
audited exactly like a button, and the entry names the person it acts for.

**The door itself is in the chain too** (2026-09-21). The four public actions —
signing in with a password or a code, asking for a code, signing out — are
answered before `Registry::call`, because they are what a caller does when they
have no session for the registry to check. They are still writes: a session row
is created, a code is minted, an attempt is counted, an account is locked. So
they write their own entries, in the same shape the command line uses for an
act that is not an action: `auth.signed_in`, `auth.signed_out`,
`auth.code_issued`, `auth.sign_in_refused` and `auth.locked_out`. A refusal
names the machine, because which person was at the keyboard is exactly what a
refused sign-in does not establish, and the typed address is its input. Nothing
carries a password, a code or a token. Until the phase-2 audit an owner could be
locked out of their own workspace and the chain said nothing at all, while the
same code handed out by an operator was recorded — the record answered "who was
given a way in?" only for the door nobody uses.

## Consequences

A handler never checks a role and never writes an audit row. A screen that reads
rows is refused exactly where its action is, because opening it calls that
action.

Three honest limits are written down rather than discovered later.

The chain proves nothing was changed or removed from the middle. It cannot
prove nothing was removed from the end: somebody with the rights to drop the
table's protections can delete the newest entries, or all of them, and what is
left is still a whole chain, only a shorter one. Only a record of the head kept
outside the database can close that, and the same somebody could rewrite a
record kept inside it. It arrives with signatures, in the phase that needs
regulated evidence.

The change and its audit entry are two writes, because a handler writes in
transactions of its own. A call that stops between them no longer leaves a
change the chain does not mention: see the amendment of 2026-12-11. And operator and
accountant are the same role today, because every module in this build is
operational; the difference arrives with the finance modules and will be drawn
from a module's own declared group rather than from a list of names.

## What was considered

**Permissions as rows per workspace**, so a customer can invent a role.
Rejected for now: the customisation ladder (ADR 0007) says a customer changes
what the product does through configuration, and nobody has asked for a sixth
role. The check is in one function, so this can become a table lookup without
touching a handler.

**Audit written by each module**, which is what the previous system did. It is
how twelve shapes happen.

**Signing the chain**, so an entry cannot be forged by somebody with database
access. Deliberately not done: it needs a key, a place to keep it and a rotation
story, and the chain already makes tampering visible to anybody who checks. A
signature belongs with the phase that needs regulated evidence, not before it.

## Amended 2026-10-02: what the chain says about a person (spec 014)

The chain cannot forget, so it holds a person's address only where the record
needs it: as the actor of what they did themselves (`actor_email`, inside the
hash, so a copy of the database cannot name somebody else and still verify).
Everywhere else it names an account by its id. The door writes the account's id
for a code handed out and a lockout, and the workspace's pseudonym of what was
typed for a refusal (`identity::pseudonym`: a keyed digest, the same for the same
address in one workspace and different in another), so a stranger's typing is
never kept. The actions that change an account hide its address and name the way
a module's personal fields are hidden, and the id beside them says whose account
it was. When a person deletes their account, what stays is what they did, under
the address they did it with: a record the workspace must keep, named on the
privacy page with how long.

## Amended 2026-10-05: the actor by account alone (spec 029)

The paragraph above is overtaken for new rows. A row names whoever acted by
their account id alone; `actor_email` is written empty and hashed empty, so
deleting the account leaves nothing in the workspace that ties the id back to
an address, backups aside (the condition of Yerly's spec 006). The chain is
never rewritten: rows written before keep the address they were written with
and still verify. Read back, a row shows the account's address as it is now,
or "Deleted account" for one deleted; asked by an address, the chain finds the
account's rows and the older rows that carry it. A module that records who did
something keeps the account id the same way and shows it through `fn::who`;
the server's log lines name the id. A source scan fails the build when an
address is kept anywhere else (`nobody_is_recorded_by_their_address`).

## Amended 2026-12-11: a change is never left out of the chain

The change and its entry were two writes, and a call that stopped between them
(a server that died, a request dropped when the person hung up, an append the
database refused) left a change the chain did not mention, said only in the
server's log. The test that showed it injects the fault after the handler has
committed and before the entry is written.

One transaction around the handler was considered and not taken. SurrealDB
3.3.5's client can hold a transaction open across calls (`Surreal::begin`), but
every handler writes through the handle's connection, and many send their own
`BEGIN … COMMIT` through `Handle::guarded`, which a transaction around them
would have to replace in every module.

The door writes ahead instead. Before the handler runs, it writes a row in
`audit_open`: who, which action, which record when the input names it, and the
names of the fields sent, never their values (a handler can say a field is
personal while it runs, and the row is written before it does). A write that
cannot be opened does not happen. The entry and the deletion of that row are
one transaction. A write that owes no entry (refused, or one that says it
changed nothing, or a person's own preference) deletes its row when it ends.

A row left behind is a write that began and was not seen to end, and the chain
takes it in as an entry of its own: the same actor and action, the fields sent,
and `after` saying `{"unfinished": true, "began": …}`. A dropped call is closed
at once; a call whose entry failed is closed when the call ends, and when the
chain still says no, later. After a crash, the next entry written in that
workspace takes in every row older than an hour (`audit::OPEN_FOR`) first. A
write still running after an hour is recorded twice, once as unfinished and once
as it ended: more than the truth, never less. Two closers of one row cannot both
write it: the entry is written only while the row exists, in the same
transaction that deletes it.

What stays: writes recorded outside the door (signing in, a payment provider's
callback, a passkey's lifecycle) write their entry after their change as before,
and still only log when it fails.
