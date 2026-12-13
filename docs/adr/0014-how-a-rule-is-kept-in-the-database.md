# 0014 — How a rule is kept in the database

**Status:** accepted
**Date:** 2026-09-16
**Relates to:** 0007 (a tenant is a database — this narrows what that buys),
0011 (one door, one check, one chain — this is how the check is made atomic).

## Context

The previous system kept 1,128 business rules, most of them in PostgreSQL: 600
CHECK constraints, 34 triggers, partial unique indexes, foreign keys and
row-level security. SurrealDB has none of those spellings, and phase 2 cannot
enforce anything in a schema until the replacements are settled. They were
settled by running them, not by reading documentation: four probes and two
readers who re-ran the load-bearing claims, on 2026-09-16, against SurrealDB
3.2.4 and a 3.2.3 server.

Three of the four things we expected to be true were not.

## Decision

**A check and the write it guards travel as one string.** `Handle::guarded()`
takes a body, wraps it in `BEGIN … COMMIT` and sends it as a single query. The
caller never writes `BEGIN` or `COMMIT`, so there is nothing to forget, and a
body that tries is refused.

Not the driver's `Surreal::begin()`, which exists and looks right. A statement
that fails inside one of those does **not** abort it — neither does a `THROW` —
so a caller who does not inspect every response commits half its work. Under a
hundred concurrent writers it committed one; the one-string form committed a
hundred.

One string makes a body all or nothing; it does not make two bodies take
turns. A body that reads, decides, and then creates a row of its own is not
refused when another does the same at the same moment: six grants checked
against one limit at once all landed, and so did eight campaigns (Yerly,
measured on surrealdb 3.3.0 in memory with real threads, 2026-10-08). What
makes them take turns is a write both make to one row, a unique index, or one
statement (the amendment of 2026-10-06 below).

Not two `query()` calls either. `query("BEGIN")` answers `Ok` and does nothing;
the write after it is already committed when it returns; the `COMMIT` is refused
with *Cannot COMMIT without starting a transaction*. Two callers doing
read-decide-write that way both sold the same last seat.

**Idiom 10, at most one active row of a kind.** SurrealDB has no partial index —
every conditional form is a parse error. But a `UNIQUE` index skips `NONE`, so
the partial index is a computed field and an ordinary unique index:

```surql
DEFINE FIELD active_key ON calibration
    VALUE IF state = 'valid' THEN instrument ELSE NONE END;
DEFINE INDEX calibration_one_valid ON calibration FIELDS active_key UNIQUE;
```

History is free, a second active row is refused, and a promotion is caught too.

**Idiom 11, a reference that must exist.** `TYPE record<product>` does **not**
check existence: a row pointing at a product that was never created is accepted
and written. It is a check on the table name, not a foreign key. Every must-exist
reference therefore carries `ASSERT record::exists($value)`.

**Idiom 12, a rule that reads another table.** A `DEFINE EVENT` may `SELECT` any
table and `THROW`, it runs inside the write's own transaction, it sees rows
written earlier in that same transaction, and its throw rolls the whole thing
back. That is the mechanism availability, lot expiry and the calibration lock all
need.

Not the computed-view form (`DEFINE TABLE availability AS SELECT …`). On
SurrealDB 3.3.0 a view did not survive a takeout and restore: the export wrote
tables alphabetically, the view's definition ran before the table it reads
existed and failed, the following `INSERT` created it as an ordinary table, and
the guard never fired again. An overdraw of −100 was then accepted and the
figure it protects frozen for the life of that workspace. 3.3.4 writes a view
after the tables it reads (measured, spec 137), so that reason is gone; the
event stays the idiom, because it is the form that refuses a write inside the
write's own transaction, and a restore of this product puts back the build's
own definitions whatever a takeout carried.

**Idiom 13, a required reference that says so in words.** An `ASSERT` on an
`option<T>` field **does not run when the value is NONE**. Measured, not assumed:
`TYPE option<record<uom>> ASSERT $value != NONE` writes the row with no unit at
all rather than refusing it.

So "required" cannot be written as an option with an assertion against nothing.
`TYPE record<uom>` does say required — but SurrealDB words a *type* refusal
differently from an assertion's, so it falls through to `db.unexpected` and a
500, for what is a person choosing a unit that is not in the list. That is a
refusal nobody can act on.

The shape that works is both, split: the type allows the absence and a
`DEFINE EVENT` refuses it, by name.

```surql
DEFINE FIELD OVERWRITE unit ON product TYPE option<record<uom>>
    ASSERT $value = NONE OR record::exists($value);

DEFINE EVENT OVERWRITE product_is_counted_in_something ON TABLE product
    WHEN $event != "DELETE" AND $after.unit = NONE
    THEN { THROW '{"code":"products.no_such_unit","field":"unit"}' };
```

Two lines for one rule, and the reason belongs between them. The assertion still
catches a reference that points at nothing; the event catches the absence and
tells the caller which field, in a code their dictionary has words for.

### 14. A bound `None` is NULL, and an `option` column takes NONE

SurrealDB has two words for absence and a column only knows one of them. A Rust
`Option::None` crosses the driver as **NULL**; a field declared
`TYPE option<string>` accepts **NONE** and refuses NULL outright:

```
Couldn't coerce value for field `transition`: Expected `none | string` but found `NULL`
```

So a value that may be missing is coalesced on the way in, and the write says so
rather than the caller remembering:

```surql
CREATE approval_request SET transition = $transition ?? NONE;
```

The same applies to a `decimal`: it crosses as text, so a column of that type
needs `type::decimal($value)` and not the bare binding. Both are the kind of
thing that works in every test whose fixture happens to supply a value, and
fails the first time somebody leaves one out.

### 15. A dot follows a link inside an event body, and not in a transaction's own statements

The line matters and it is narrower than it first looks. Measured on 3.2.4:

| where | `$row.link.field` |
|---|---|
| inside a `DEFINE EVENT` body | **works** |
| a transaction's own statements, link held in a `LET` | fails |
| a transaction's own statements, a literal record id | fails |
| a transaction's own statements, a link inside a `SELECT`ed object | fails |
| a field of a `SELECT`ed object that is not a link | works |

The failure does not name links. It says

```
Specify a database to use
```

which sends whoever reads it to look at the connection, and the connection is
fine.

So a guard reads what it points at directly, which is what makes idiom 12 cheap:

```surql
DEFINE EVENT stock_move_guard ON TABLE stock_move WHEN $event = "CREATE" THEN {
    IF $after.qty > 0 AND $after.location.issues_to_work
        AND $after.lot.expires_on < time::now() {
        THROW '{"code":"stock.lot_expired"}'
    };
};
```

and a transaction's own statements read the row into a plain object first:

```surql
LET $step = type::record('approval_step', $id);
LET $s = (SELECT * FROM $step)[0];      -- an object, not a link
LET $request = $s.request;
LET $r = (SELECT * FROM $request)[0];   -- again, because $s.request is a link
IF $r.state != 'pending' { THROW '{"code":"approvals.already_resolved"}' };
```

`UPDATE $step SET …` on the link itself is fine; it is only the dot that is not.

### 16. `??` binds looser than `=`, which is the opposite of most languages

```surql
RETURN IF $v ?? NONE = NONE THEN 'absent' ELSE 'present' END
```

With `$v` set to a real value, that answers **`absent`**. It parses as
`$v ?? (NONE = NONE)`, so the condition is the value itself, which is truthy,
and the `THEN` branch runs exactly when there is something there. Brackets fix
it and are not optional:

```surql
amount = IF ($amount ?? NONE) = NONE THEN NONE ELSE type::decimal($amount) END
```

This cost an afternoon of every approval request storing its amount as nothing,
and every test passed, because each of them wrote an amount and none of them
read one back. That is the shape of the failure worth remembering rather than
the precedence: **a column nothing reads back is a column nothing protects.** A
test that writes a value and checks the refusal is not a test that the value
arrived.

### 17. A guard that sums the ledger costs one read per row, every time

Idiom 12 — a rule reads another table at write time — is what makes the never-negative
guarantee structural: the sum that decides whether a move may happen is inside
the writing transaction, so no second door can go round it. The cost of that had
never been measured, and ADR 0019 said so.

It **grows with the length of the ledger for that product, lot and place, and
grows faster than the ledger does**. Measured by
`scripts/rehearse/how-heavy.sh`, one issue through the real HTTP door, in a
workspace of 100,000 partners and 20,000 products, with every move on one
product in one place — 2026-09-18, an Apple-silicon laptop, macOS 27.0, SurrealDB in
memory:

| ledger | one issue, guard and all | per row |
|---|---|---|
| 10,000 | 174 ms | 17 µs |
| 50,000 | 817 ms | 16 µs |
| 100,000 | 2,172 ms | 22 µs |
| 200,000 | 2,730 ms | 14 µs |

Roughly linear at about 17 microseconds a row, and nothing about it flattens:
the index on `(product, lot, location)` narrows *which* rows are read, not *how
many must be added up*. You cannot page a total. **Two and a half seconds to
give one drum out** is the number to keep: it is not a report anybody can run in
the background, it is a person at a counter.

The reads beside it are flat and cheap — what is on hand answers in 24 ms
against the same ledger, because it is one row per key that the guard keeps —
which is the whole of the fix, below. Average cost takes 245 ms, because it is a
second aggregate over the same ledger, exactly as ADR 0019 warned.

Two things follow.

**Bulk loading through the guard is quadratic.** Seeding N moves is N sums over
an average of N/2 rows. With the guard on, a batch of ten thousand rows on top
of twenty thousand had not finished in forty seconds and was still slowing down.
That is a fact about imports and migrations, not about what a person waits for —
a person makes one move at a time — but an import is exactly where somebody will
meet it. `how-heavy.sh` takes the guard off for its seed and puts the definition
back verbatim, and fails the run if it did not come back.

**The fix is available and is not taken here.** `stock_on_hand` already holds the
balance for exactly the key the sum is over, written by this same event. The
guard could read that one row and add the new quantity — constant time — and two
writers would still collide on it, because the collision is about writing the
key, not about the sum. What that costs is robustness: today the sum is
authoritative and a wrong `stock_on_hand` row is corrected by the next move,
where an incremental balance would carry the error forward. A move written with
the guard off — an import, a repair, this rehearsal's own seed — would leave the
figure wrong for good.

That is a trade worth making deliberately rather than at the first slow screen,
and it wants a recompute action beside it. It is written down here so that the
next person to find a valuation screen slow does not have to rediscover the
measurement, the fix, or what the fix costs.

### 18. A read inside the writing transaction protects against nobody — and an owner's function is only such a read

Proposed on 2026-09-18 as the way to settle contract rule 10: the module that
owns a table publishes `DEFINE FUNCTION fn::<owner>_<question>`, and another
module asks it inside its own transaction, "so idioms 11 and 12 stay safe". A
design review refuted the reason. **A read takes part in no conflict
detection** — idiom 12 measured this and the stock guard is built around it —
so a question asked inside a transaction is no protection against a
concurrent writer, whether it is an inline `SELECT`, a link followed with a dot,
or a function. What protects is a key both writers write. And no cross-module
lookup in this product runs inside a transaction anyway: each one turns a code
a person typed into an id before the write, and the write re-checks the link
with `record::exists` (idiom 11).

The function itself was measured and works as a transaction's own statement —
it sees the transaction's uncommitted rows, a later `THROW` takes everything
back, it is callable from another table's event, it returns a link or `NONE`
and a list, it belongs to one tenant's database — and a second
`DEFINE FUNCTION OVERWRITE` of the same name replaces the first without a word.
That last fact is why rule 10 says a name is defined in exactly one file.
`src/platform/tests/idiom_18_the_owner_publishes_a_question.rs` keeps the
measurements for the day a rule genuinely needs a lookup by code inside a
transaction; that day also needs `fn::<key>::<question>` naming, a check that
the body writes nothing, and a readable refusal for a function that is missing.

Rule 10 settled on Rust lookups in the owner's `published` module and fields
listed in `[publishes]`.

### 19. A rule about "today" compares with a day written on the row, never with `time::now()`

Added on 2026-09-19, for the rules phase 2 closes on: a lot past its expiry,
a calibration past its due day, a maintenance plan that has come due.

`time::now()` inside a schema event is the database's instant. It cannot know
the workspace's timezone — at 21:30 UTC it is already tomorrow in Istanbul —
and a test clock cannot move it, so "thirty-one days later" could only be
rehearsed by waiting thirty-one days. ADR 0007 already says a calendar day is a
plain date in the tenant's timezone; this is how a rule keeps that.

**The action writes the day on the row, and the rule compares days.** The day
comes from `ctx.today()`: the workspace's timezone, read at the door, on the
clock the database was handed (`Db::with_clock`; a development server can be
started `--clock-days-ahead N`, a release build refuses to). A stock move
carries the day it was made, and the guard asks whether the lot expired
before that day. A scheduled run is handed `$today`; an alert rule is handed
`$today`; an approval effect is handed `$today`.

A day is a `YYYY-MM-DD` string, so comparing two days as text compares the
days. `a_context_s_day_is_the_workspace_s_day_on_the_clock_its_database_was_given`
and `an_alert_rule_asks_about_the_workspace_s_day` hold the door; the modules
that compare days hold the rest.

The cost: a writer that forgets the day writes a row the rule cannot judge.
Where that matters the schema refuses a row without its day, rather than
guessing one.

## Consequences

**The engine decides, and the engine we test on is not the engine we ship.** The
in-memory engine lets a second row past that unique index about once in fifty
races — leaving the index and a table scan disagreeing about how many rows there
are — and loses about one write in eight hundred while telling every writer it
committed. The same races held 120 times out of 120 on surrealkv, which is what
`deploy/` starts. So:

- a concurrency guarantee is proved in a rehearsal against a real server, not in
  `cargo test`, and the tests say which is which;
- `src/platform/tests/idiom_10_one_active_row.rs` carries an `#[ignore]`d race
  with the reason written in it;
- compiling `kv-surrealkv` into the tests does not fix this: a local surrealkv
  store takes an exclusive file lock, so one process gets one connection, and the
  pool opens one per database. Proving it needs a server.

**Every concurrency test must say `flavor = "multi_thread"`.** `#[tokio::test]`
is single-threaded, so tasks interleave only at await points. The same race that
reads `0 of 48` under the default attribute breaks `8 times in 60` with real
threads. Every such test written before today proves less than it appears to.

**A refusal must be read from the right statement.** When a transaction fails,
SurrealDB marks every one of its statements *not executed due to a failed
transaction* except the one that actually failed, and the driver's `check()`
returns the lowest-numbered error — a placeholder. Read naively, every module's
refusal reaches its client as a 500 and a write conflict is never recognised as
one. `Guarded::run` takes the first error that is not a placeholder.

**A cross-table guard costs a read per write**, which is what the previous
system's triggers cost too. Measured overhead: about 43% for an `ASSERT`, about
7% for a reference check, flat in the size of the table being read.

**Idiom 12 binds the restore path.** A tenant restored from a takeout must have
its module schemas applied again afterwards, or its events come back without the
tables they guard. That is a condition on `tenant::restore`, not an optimisation.

**Amended 2026-10-06: write skew, and no clearing on a request's way.**
SurrealDB 3.3's engines give snapshot isolation, not serializable (surrealkv
0.21.4: "Locked reads therefore do not prevent write skew"). A rule that
spans several records is guarded by a write to the same record (a period's
row, a stock counter, a reservation's slot, a person's lending slot), a
unique index, or one statement — never by reading and then deciding — and its
spec carries a race test of at least eight writers on a real surrealkv server
(`just rehearse`). And a request never clears rows that are not its own: a
`DELETE … WHERE` in a request's transaction reads the whole table and made
every request writing that table at the same moment fail with `db.conflict`
(the door's counts and the retry keys, Yerly, 2026-10-06). What is stale is
ignored by its readers and cleared by one sweeper per server (`door::sweep`).
**A request's path writes no shared row**: a key or setting kept in one row
is read, and made only the first time (`identity::pseudonym`'s key); a count
is kept per caller and window, never in one total. A row shared by design, a
notice to a role that everybody holding it reads, is written through
`Handle::guarded`, which runs the write again when two collide (`just
rehearse crowd`: sixteen of the staff reading one notice beside forty people
at the door, refused on every run before). What collides on surrealkv is two
writes to one row: an `UPDATE … WHERE` that reads the whole table but writes
only its own rows (a table's guest passes, a wrong code's live codes) was
never refused there (measured on surrealdb 3.3.0, surrealkv). A connector's
code and refresh token (spec 036) are each spent by the one statement that
writes their own record as spent and says whether it did: eight bringing one
at once are given one set of tokens (`just rehearse connector`, ten rounds).
A workspace's requirement of the second step (spec 035) is kept by neither: a
sign-in that read "not required" a moment before the owner's switch, or a
person turning their app off in that moment, writes nothing the owner's write
shares. What holds the rule is a read of what was written, at every request:
`authenticate` reads the session and the requirement in one statement and
refuses a person's session no code from an app opened while it is required,
and turning an app off unmarks the session it is turned off in. Eight at once,
the owner requiring it while seven sign in, leave none of the seven with a
session that works (`own_second_step.rs`, in memory: the guard takes no turn
the engine gives, so a server would add nothing).
An instrument's rules (spec 034) meet on one row per instrument,
`equipment_key:<id>`: a booking writes it before it reads the instrument's
live bookings and its open faults, a fault writes it when it starts or stops
stopping the instrument, and a meter reading writes it beside its own row. So
two bookings of one slot, a booking beside the fault that stops its
instrument, and two readings of one meter collide there, and the second, run
again, sees the first. A plan's one open request is a unique index only open
work carries (`open_plan`, idiom 10), and a fault's one request is the fault's
own row. Eight writers over two servers on surrealkv leave one booking of an
overlapping slot, no booking written after the stopping fault, readings that
never go down in the order they were stamped, and one open request per plan
(`just rehearse equipment`; measured on surrealdb 3.3.0). Without the booking's
key the in-memory race books one slot twice on the first round, and without
the fault's a booking lands beside it unseen (`equipment/tests/bookings.rs`).
Looked back on 2026-10-08 (spec 071), the ledger and the bank of specs 027
and 028 had three gaps. **A month's close** wrote the period's row and an
entry only read it, so a posting begun before the close committed after it:
the month changed after the owner closed it (a reader between the two saw it
closed without the entry). Every entry and every close or reopening now writes
the month's key, `fiscal_period_key:<month>`; entries already met each other
on the journal's number, so it adds no wait between them. **A bank line's
match** recorded the payment and moved the line in two transactions, and the
second only `WHERE version = $version`: two people confirming one line to two
invoices of its amount both recorded a payment, and a line confirmed and set
aside at once ended set aside with a payment from it. The line is now taken
by a statement that writes its own row at the version the person saw, refuses
when it changed nothing, and records the payment in the same transaction —
the invoice module hands the payment over as SurrealQL with its values
(`published::transfer`, `transfer_voided`) instead of writing it apart. **An
update `WHERE version = $version`** that matched nothing answered as if it had
written: a cheque moved two ways at once told both people it moved. A write
at a version now throws `stale` when it changed no row. Held open on
surrealkv, a posting beside the close fails on the key; eight writers over two
servers leave no posting after the close, one payment per line, a line set
aside with none, and one move of a cheque (`just rehearse books`; measured on
surrealdb 3.3.0). Without the fix the held posting lands in the closed month,
and every in-memory race is red on its first round
(`accounting/tests/rules.rs`, `bank/tests/rules.rs`). The same silent
`WHERE version = $version` stands in other modules; it loses a write that was
answered as done, which no rule here forbids, and is left to its own spec.
**A write at a version says when it changed nothing** (spec 072, 2026-10-08).
The twenty-five left by spec 071 — documents and contracts, invoice drafts,
purchase, quality, sales subscriptions, webhook endpoints — now refuse with
their module's `stale` in their own SurrealQL (`LET $changed = (UPDATE …
WHERE version = $version RETURN VALUE id); IF array::len($changed) = 0 {
THROW … }`). Two changes at one version, raced in memory in five of those
modules, kept both and answered both "saved" before, and keep one and refuse
the other now. A test reads every Rust file of the product and fails, naming
the file and line, on an `UPDATE` of one record made at a version that neither
refuses so nor hands its rows to a Rust variable
(`a_write_at_a_version_says_when_it_changed_nothing` in
`platform/tests/source.rs`; it named all twenty-five before the fix). An
incident escalated twice at once was already kept to one nonconformity by the
unique key on its incident; the second is now told it was escalated, not
`db.duplicate`.
