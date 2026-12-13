# What a reviewer asks

Every line here is a scar. Something on this list was true of a change that
looked finished, and each one cost a day or would have cost a customer. Run
`just lint` and `just test` first; this is for what they cannot see.

Not all of it applies to every change. A line that does not apply is answered
"not this one", not skipped in silence.

## The door

- [ ] Does every new verb go through `Registry::call`? Nothing reaches the
      database around the door, and that includes a job, a rehearsal and an
      agent.
- [ ] Does it name the permission a person needs, and is that the same
      permission the same act needs elsewhere?
- [ ] If it writes, is the whole act one transaction — the check and the write
      it guards in one string, never two calls (ADR 0014)? And if two of
      them at once must not both pass, do they write one row, meet a unique
      index, or are they one statement? One string alone does not make them
      take turns.
- [ ] Is its refusal a **code**, with the field it concerns on it? A refusal
      with no field cannot be shown on the box that is wrong, and a person then
      reads "something is wrong with this form".
- [ ] Does the answer echo back what was asked, where a form needs it? A wizard
      that forgets what was typed sends the person back to the first step.

## The database

- [ ] Is a rule the database can keep kept **by the database**? A read that
      decides and a write that follows are two writers' worth of wrong: two
      people at the same moment both pass the read. A unique index, an `ASSERT`
      or an event inside the transaction, not an `if` in Rust.
- [ ] Does a unique index skip `NONE` where "no value" must not collide?
- [ ] Is anything stored that can be worked out from what is already there?
      (Contract rule 3. A count on a job, a total on a ledger.)
- [ ] Does a number carry the unit and the rounding it was measured in? A
      quantity converted and stored without its unit is a thousandfold error
      waiting for somebody to change the unit.
- [ ] Is text a person typed ever built into a query body? It travels as a
      bound parameter, or the boundary scan refuses it — and if it truly
      cannot, it is named in `WRITTEN_BY_THE_CODE` with the reason.
- [ ] Is the result of every statement looked at? The driver reports a failed
      statement inside the response, so a write whose response is dropped fails
      in silence.
- [ ] Does applying it twice leave the same thing? Schema, seeds and migrations
      all run again on every boot, and a default somebody deleted stays deleted.

## What it keeps

- [ ] Does it keep anything about a person it does not need — a phone, an
      address, a cell of a file somebody uploaded? What is kept for ever must
      earn it, and a copy nobody needs is a copy that leaks.
- [ ] Can what it keeps be deleted when the person asks? If the row can never
      be deleted, it must not hold the thing.
- [ ] Does anything secret reach a file that leaves the machine — a takeout, a
      log, an export, an audit entry?

## The words

- [ ] Does every code it can answer with have a line in **every** dictionary,
      and does the text say what the person should do next?
- [ ] Do the README, `module.toml` rule rows and the doc comments say what the
      code now does? A promise the code stopped keeping is worse than no promise:
      the next reader trusts it.
- [ ] Is a closed set shown in words rather than as the value stored?
- [ ] Is the source English and the maintainer's vault Turkish, with any
      deliberate Turkish in code marked `// turkish-on-purpose: <why>`?

## The client

- [ ] Does the screen say what is required before it sends, and does the
      server still refuse it if the client is lying?
- [ ] Does a list that can grow page by a key, never an offset?
- [ ] Does anything that fills by itself — a bell, a live list — also fill when
      it is opened? A stream dies quietly; a person opening it has just said
      that this is the moment they want to know.

## The tests

- [ ] Is there a test that goes **red** without the change? Break the fix on
      purpose and watch it fail; a test that passes either way tests nothing.
- [ ] Does the test look for what it means? A needle that matches a random
      record id or a timestamp passes for the wrong reason, and fails at
      random later.
- [ ] Does it depend on another test having run, or on a fixture that another
      change can make fail silently? Setup that fails without failing the test
      is how a rehearsal came to report an empty warehouse.
- [ ] Is what the product now does proved against a **real** server where it
      matters — two writers, a live query, a restart, a restore? That is what
      `just rehearse` is for.

## Before it goes in

- [ ] `just lint` and `just test` green, and the rehearsal that covers it run.
- [ ] Does it change what somebody else's module or the deployment guide has to
      do? Then that document changes in the same commit.
- [ ] Is a decision in it bigger than the change? Then it is an ADR, and the
      ADR says what was measured, on which version.
