# 0010 — Who is asking: people, sessions and the request context

**Status:** accepted
**Date:** 2026-09-15

## Context

The previous system had four authentication schemes, 635 role assertions written
out at call sites, and 305 protected endpoints with no check on any of them. Its
rate limiter lived in one process's memory, so a second server doubled every
allowance and a restart cleared them all. A handler received a database pool and
a bag of optional values, so "which organisation is this" was a question every
one of 243 call sites answered for itself, and twenty-six of them answered it
wrongly.

None of that was carelessness. It is what happens when who-is-asking is a thing
each piece of code works out rather than a thing it is given.

## Decision

**People live inside the tenant's own database.** There is no user table shared
between workspaces, so there is no filter to forget. The price is that the same
person working for two workspaces has two accounts; the previous system paid the
opposite price and it cost more.

**Two ways in, one thing out.** A password (argon2id) or a six-digit code sent
by e-mail both end in a session token. The token is shown once and stored as a
SHA-256 digest, so a copy of the database is not a ring of working keys. A
session lasts thirty days, absolutely, with no refresh: at the end of it a
person signs in again.

**Brute force is counted in the database.** Five wrong passwords lock an account
for a quarter of an hour, and a second server sees the same lock.

**Changing what somebody may do, or what they sign in with, ends their
sessions.** A token that goes on acting with authority its holder no longer has
is the whole problem in one sentence.

**A request context cannot be built without a tenant and a person.** Every
action receives one. It carries the tenant's database, already pointed at the
right one, and the tenant's files, and nothing in it can name another workspace.
A handler that cannot be called without knowing who is calling is a handler that
cannot forget to ask. (One exception since spec 083, and what keeps it the only
one: amended 2026-12-09, below.)

**The sign-in screen is a surface the platform ships.** There is no login page
in the web client, so the mobile and desktop clients get the same door for
nothing, and an agent can be shown it too.

## Consequences

A workspace's export carries its people; deleting a workspace deletes them.
Single sign-on, when it comes, is another way to produce a session and changes
nothing after that point. The portal for phase 3 is a session with a different
`kind`, not a sixth role.

An event stream cannot carry a header, so what it uses travels in an address and
ends up in logs. That is why listening needs a ticket that lasts a minute and is
spent when it is used, rather than a session token.

## Amended: a second step (spec 031, 2026-10-05)

A product may ask its people for a second step: a six-digit code from an
authenticator app (RFC 6238: HMAC-SHA-1, thirty seconds), after the password
or the e-mailed code. Built once, in the platform and the door, rather than as
a third way in. A product turns it on by giving the door a key
(`Product::second_step`) and calling `identity::sign_in_for_a_second_step` from
its own first step, which then opens no session: a sign-in of kind `waiting`
that can take the second step and nothing else, for ten minutes. The door draws
the two screens — the code, or setting the app up with a QR code and its
`otpauth://` link — and takes the code (`auth.second_step`). Five wrong codes
end that sign-in and not the account, as ADR 0030 has it for e-mailed codes; a
code is taken once. The secret is sealed with AES-256-GCM under a key the
server reads from its secrets folder, which never enters the database, a
takeout, a log or the chain; a takeout restored under another key asks those
accounts to set their app up again and says how many. An account that has an
app is never given another by signing in — a stolen mailbox would otherwise add
one — and only the operator's command (`xlarge-server admin user reset-second-step`,
on the owner's word) takes it away. The company console turns it on first;
xlarge and Yerly keep one step until they choose otherwise.

**Amended 2026-10-07: an outside actor.** Yerly Tech's support console acts on a
product through that product's company door, by one of its accounts (Yerly's
spec 017, xlarge's spec 036). The door opens the machine's own context and
asks `Ctx::acting_for("console", "<number>")`: a principal with the machine's
authority, named `console:<number>` and of kind `console`, so the chain says
which account of the console did it, never `system`, and `once::call` keys a
retry per account. Only the machine's context may make one, so no session can
become one, and its kind may be none the platform makes itself (`person`,
`agent`, `portal`, `stream`, `waiting`, `guest`, `public`, `system`). Like the
machine, it decides nothing that waits on a person's own word: an approval, a
delegation, a lending.

**Amended 2026-10-08: a person's own second step, an owner's requirement, and a
product's session length (spec 035).** A product that leaves the step off but
has a sealing key lets a person turn a code from an app on from their account:
the QR code and the link, then the app's first code, which keeps it and ends
their other sessions. Turning it off asks for a current code, so a session left
open on a shared computer cannot take it away; five wrong codes end the session
they are typed into. An owner may require it of everybody, once their own app
is set up, and reset another person's lost phone (the person is mailed who and
when, with no code or link); their own is turned off with a code, or by the
operator's command. A session records whether a code from the app opened it
(`stepped`), and while the workspace requires the step, `authenticate` refuses
a person's session that it did not, at every request: requiring the step ends
nobody's session by a sweep, and a sign-in or a turning-off in the same instant
still meets it at the next request. Every way in that takes one step — a
password, a mailed code, joining with one — refuses somebody who is asked for
two (`identity.second_step_needed`), which closed a way round the step that a
product turning it on for everybody had through `identity::sign_in`. A product
says how long a person's session lasts by role (`identity::sessions_last`,
from `Product::session_length`); thirty days, unless it says otherwise. A role
changed already ended every session the person holds, so one moved to shorter
sessions keeps none of the longer ones. An agent's session, an API key and a
guest's pass take no second step, and `auth.` and `identity.` are never lent.

**Amended 2026-10-09: single sign-on (spec 074).** A third way in beside a
password and a mailed code, still ending in a session: a workspace's owner
connects one OpenID Connect provider, and an account the workspace already
has signs in through it; nobody is made by signing in. The authorization code
flow with PKCE, a `state` and a `nonce`, sealed under the server's key and kept
by the tab that started it, so only that tab finishes it (a login CSRF the
security review found in a flow kept in the database); the `state` is spent
once, by a record created when it comes back. The ID token is checked with the
algorithm the provider's key decides (RS256 or ES256; `alg: none` is no header
at all to `jsonwebtoken::decode_header`), then its issuer, audience, times,
nonce and a verified address (`email_verified`, or Entra ID's `xms_edov`) at
an allowed domain — measured on jsonwebtoken 11.1.0. The first sign-in binds
the account to the provider's issuer and subject, and from then on that
subject, not an address, opens it. A person asked for the second step waits
for it as after a password. The provider is reached only through the egress
check; the browser returns only to the workspace's own address, which the
product says (`Product::single_sign_on_returns_to`), never a request; the
client secret is sealed like a model's key and carried by no takeout; every
refusal says the same words to the person and names its check to the chain.

**Amended 2026-10-12: counted before it is checked (spec 080).** A security
audit of 2026-10-11 found four ways round the door. A secret being set up was
the account's, shown to every sign-in until its first right code, so somebody
with the password copied it in one window and the rightful person scanned the
same one in another: it is now kept with the session that showed it
(`authenticator_setup`), another sign-in is shown its own, and the first right
code keeps its own as the account's app and removes the rest. A code is counted
against its sign-in before it is compared, so a burst at one sign-in is cut at
five rather than all compared. The second step's last write checks that the
sign-in waiting for it is still open and opens the session in the same
transaction, so a new password landing while a code is on its way either ends
the sign-in first or ends the session it opened. The key the chain's
pseudonyms are made with (`door_key`) no longer travels in a takeout beside the
pseudonyms, and a deleted account keeps no app.

The door read a caller's count before the slow check and wrote it after, and
the account's lock did the same, so a burst was never turned away (two hundred
wrong codes at once in the console, none refused). A way in that checks
something worth guessing at now counts the attempt first (`door::attempt`) and
takes a right one back (`door::came_in`), so twenty are checked and the rest
turned away, while an office of twenty-five signing in from one address is
let in. An account's password is compared only while fewer than ten of its
passwords are being compared at once (`identity::AT_ONCE`, a count that a
minute without a start clears), so a burst at one account compares at most
fifteen before the five wrong ones lock it; an e-mailed code is counted in the
transaction that looks it up, and spent there. `door::is_shut` and
`door::turned_away` stay for the products that call them, said not to hold
under a burst. A product counts a wrong answer it checked itself against the
account's lock with `identity::count_failure`; the platform's own second step
does not (ADR 0030). `just rehearse door-burst` holds all of it over two
servers on surrealkv.

A takeout is put back by the door (`xlarge_door::restore`), with what only a
product knows asked of it through `Product` (its modules' schemas, how they are
brought up to date, what a restored workspace is given, what is personal), so
a product with no modules of its own — the console — restores one as the
server's command does. The restore now takes away the apps sealed under
another server's key (`second_step::after_restore`), which spec 031 promised
and nothing called: their people set one up again at their next sign-in
instead of meeting a key nobody here can open.

## Amended: the one door across, and the wall that keeps the rest shut (2026-12-09)

"Nothing in it can name another workspace" stopped being true twice, and only
one of them was meant. `Ctx::in_a_member` (ADR 0040, spec 083) opens another
workspace of the same group, as the machine, when the person asking is an
active owner of both; anything else is `group.not_yours`. That is the one
exception, and it checks its own case.

The other was not meant. A context holds the server's database (`Ctx::db`), and
`Ctx::system` and `Ctx::operator` open any workspace from it by key, so one
line in a handler could read another workspace and no check would fail. The
server and the door need all three: scheduled work, sign-up, the command line
and the workspace's own console start there. A module needs none of them.

So the rule is held where module code is read, not by the type:
`module_boundary::a_module_opens_no_other_workspace_and_holds_no_server_database`
reads every module's non-test Rust and refuses `Ctx::system(`,
`Ctx::operator(`, `Ctx::db(`, `.db()` and a renamed `Ctx`, with an
allow-list that names each remaining use and its reason; it is empty. The one
module that used `ctx.db()`, the website's site and its custom domain, now asks
`site_host::Hosts::of(ctx)`, which claims and forgets hosts for its own
workspace only and of another's host tells only that it is taken.

## What was considered

**A directory of people above the workspaces**, so one person has one account
everywhere. It makes signing in one lookup and makes isolation a filter again.
Rejected for the same reason the database-per-tenant decision was taken: the
filter is the thing that gets forgotten.

**Sliding sessions**, refreshed on use. Rejected: the previous system's
thirty-day absolute session was the one part of its authentication that never
caused a problem, and a session that never ends is a token nobody can revoke by
waiting.
