# Audit lenses

The questions an audit asks about this project. Each lens is read by one reviewer, apart from the others.

A lens is a question about this codebase, not a category. "Security" produces
findings about security in general, which are true of every project and useful
to none. "Can any path reach another tenant's database?" produces findings about
this one.

The five below are the same in every project and are worth keeping. The rest
come from what this project has decided: read `docs/adr/` and the acceptance
lists of the specs (the maintainer's private design notes). A decision is a claim, and a claim can be violated, so
every decision that matters deserves a lens.

Run them with the `audit` skill, at the end of a phase and before a release.

## The five that are always here

### Documents against code

Every claim in `docs/` that is not true, is true only in one mode, or is true
only on a path nobody takes. Walk the acceptance list of the last spec line by
line and find the code or the test that makes each line true.

This is the lens that catches an agent's own optimism, which is why it is first.

For every claim about what a library, a database or a tool does, ask which
version it was measured on. A claim with no version was written from memory,
and memory is of an older version than the one this project pins.

### Tests that prove nothing

Which tests would still pass if the behaviour they describe were broken?
Assertions that cannot fail, tests that assert on their own setup, names that
promise more than the body checks, and rules the documents name that no test
covers. Name the test and say what it fails to catch.

### What leaks

Does any refusal, log line, response body or file name carry something the
person on the other side should not have: internal prose, a stack trace, a path,
a token, a password, another customer's data? Check what a failure says as
carefully as what a success says.

### The second day

Upgrade and restore. A database with data in it, brought to the next schema. A
backup taken and put back. A server restarted while something was half done. A
thing that works on an empty database and not on a full one.

Read what builds the product somewhere other than this machine as part of this:
CI, the image, the compose file, the install guide. Is the toolchain each of
them installs at least what the product and every dependency declare they need?
No test that runs on the development machine can see it. Here a dependency asked
for Rust 1.94 while the Dockerfile said 1.90, and the build would have failed at
the first crate; the same gap sits between the SurrealDB the crate is pinned to
and the server the image starts, and between the Node the web client needs and
the one CI installs.

### The rules against each other

Rules are added one at a time, months apart, each sensible on its own. Read
`AGENTS.md`, every file in `docs/adr/` and the acceptance lists of the specs
as one document, and find the pairs that cannot both be followed: a later
decision that quietly reverses an earlier one without saying so, two documents
that name the same thing differently, a rule whose words are wider than its
author meant and now forbid something the product does.

It has already happened here. ADR 0007 gained a rule saying a model never
reaches for data three lines under a rule saying a model may be shown the data;
both were right and the pair read as a contradiction until the wording was
fixed. The ADRs most likely to argue are 0005 and 0006 about editions, 0007 and
0010 about who is asking, and 0011 and 0012 about doors and screens.

For each pair, say which one the code actually obeys. That is the honest answer
to which rule is real, and it is usually the older one, because the newer one
was never enforced anywhere.

## This project's own

These came out of phase 1's audit, which ran twelve of them, plus the one that
phase had nothing to point at and phase 2 does. Each names what to read.

### The work the business really does

**The one this project exists for, and the one phase 1's audit could not run.**
Every other lens asks whether the software is right. This one asks whether the
product would let a business do something a business must never do.

Read `docs/invariants.md` for the domains the phase touched: those rules are the
previous system's own answer to this question, 1,124 of them plus four this
rewrite added, and they are a
checklist rather than prose. Then walk a real piece of work from beginning to
end, the way somebody in a laboratory or a warehouse does it, and at every step
ask what happens when the person does the wrong thing: takes a lot below zero,
approves their own adjustment, uses a reagent that expired yesterday, enters a
result against a calibration that ran out, edits a document that was issued,
deletes a movement rather than reversing it, does two of the three approval
steps themselves.

A finding here names the rule, the step it is missing from, and what somebody
could do today because of it. Three things separate a real finding from a
worry: the rule is written down somewhere (the invariant list, a spec, an ADR),
the path is reachable by a person with a role that exists, and the wrong outcome
survives a reload. Check where each rule is enforced as well: a rule the schema
could refuse and application code merely checks is one refactor from being gone.

**What this lens runs, not only reads.** Three rehearsals under
`scripts/rehearse/` walk that work over the real HTTP door and end in counted
assertions, and this lens starts from their output (`just rehearse all`):

- `never-negative` — two servers on one database, two hundred people giving out
  one unit each from a lot that holds a hundred: `answered 200: 100 of 200`,
  every refusal the right code, the warehouse never below zero.
- `four-eyes` — the person who asked tries to approve their own stock
  adjustment through every door: refused at each, nothing posted while it
  waits, posted once when somebody else says yes.
- `thirty-first-day` — the clock moved thirty-one days past a lot's expiry and
  an instrument's calibration: the bell rings for both, and the work each one
  forbids is refused before and after a restart. `2 told, 4 refused, 0
  written`; `2 told, 0 refused, 4 written` is the finding it exists for,
  because a notification announces a rule and never enforces one.

A rehearsal that passes is evidence; one that was not run is not. Say which
were run, and on what.

### One workspace, never another

Read `src/platform/src/db.rs`, `context.rs` and every module's queries. Can any
path — a list, a report, an export, an alert rule, a job, a file, a live query,
an agent call — reach a row belonging to a different workspace? The previous
system repeated a filter 243 times and got it wrong 26 times, which is why
isolation here is structural. The question is whether anything has quietly
stepped around it.

### Everything a person did is in the chain, and the chain is honest

Read `src/platform/src/audit.rs` and every writer. Does every mutation land in
the chain, with who did it, against what, and what changed? Does anything write
a secret into it? Can two people saving at once lose an entry? Does `verify`
actually fail when a row is altered, and does it say what it cannot see?

### The door is the only door

Read `src/platform/src/registry.rs` and every route, command and tool. Is
permission checked in exactly one place, and does every way in — HTTP, the
command line, MCP, the upload door, a job — go through it? A second door that
skips the check is the defect this lens exists for.

### Refusals a person can act on

Read `src/platform/src/error.rs`, the i18n dictionaries and the web client.
Every refusal carries a code and parameters, never prose; every code resolves in
every shipped language; a refusal about a field points at the field. A rule enforced
deep in the database and reported as "something went wrong" is enforced and
useless.

### What the schema promises and what the database holds

Read every `schema.surql` against the module's tests. Is each rule a definition
the database enforces, or a sentence in a document? Does applying the file again
change nothing? Would a definition written `IF NOT EXISTS` ever reach a database
that already has the old one?

### Paging, and the row somebody just added

Read every list action. Is every list paged by key rather than by offset, does a
full page hide a new row, and does a filter survive the next page?

### Money, quantity, and the decimal that has to be exact

Read the platform types and any calculation. Is anything held as a float? Do two
currencies refuse to add? Does a derived value match the expected decimal
exactly, and does rounding happen where the policy says?

### Time the tenant keeps

Read anything that stores or shows a moment. Instants in UTC, calendar days as
plain dates, the workspace's own timezone for anything a person reads, the test
clock for anything scheduled. A year that turns in the wrong zone renumbers a
series a day early.

### What an agent may do

Read `src/apps/server/src/mcp.rs` and the agent paths. Does an agent act as a
person with a role, is it refused what that person is refused, and does the
chain say it was an agent?

### The client holds no product logic

Read `src/apps/web/src/`. Does any rule live in the client that the server does
not also enforce? Can a screen show an action the caller may not call?

### Tests that prove nothing, module edition

Beyond the general lens above: for each module, which of its declared rules has
no test that tries to break it? `just module check` is the place that should
refuse this, so check what it actually verifies.
