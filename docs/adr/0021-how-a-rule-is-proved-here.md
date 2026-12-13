# 0021 — How a rule is proved here

**Status:** accepted
**Date:** 2026-09-18
**Relates to:** 0007 (the cross-cutting rules), 0011 (one door, one check, one
chain), 0013 (what an agent may do). Written at the end of phase 2, after six
modules had used the mechanism, rather than before the first one: it describes
what exists and what it cannot promise.

## Context

The previous system kept most of its business rules in the database — 600 CHECK
constraints, 34 triggers, row-level security — and proved them with 259
integration tests. A rewrite that starts from an empty schema loses every one of
those rules unless somebody carries it across on purpose, and "we will remember"
is how a rewrite ships with half its rules.

`docs/invariants.md` is the list: every rule the legacy tests assert, one row
each, with the tables it names, the tests it came from and how the legacy
enforced it. The domains phase 2 opens were read back against their tests by a
second reader; the rest are still claims and say so in their Checked column.

## Decision

**A module declares what it does with every rule that names its tables, and the
build refuses a rule that nobody has accounted for.**

### The declaration

Each `module.toml` carries an `[invariants]` block:

- `legacy_tables` — the previous system's tables this module is the home of.
  The check works from these, not from the rules somebody remembered to list:
  a module owes every row that names one of its tables, is community, and is
  in scope for year one.
- `held` — the rules it enforces today.
- `[invariants.later]` — a rule and the phase, or the module, that will hold
  it. A phase is `P<n>`; a module is its key.
- `[invariants.refuted]` — a rule and why it does not apply here, in a sentence
  of more than twenty characters that is not a phase. A refusal is a reason,
  never a delay.
- `quantities` — every number the module stores, as `table.column`, so a new
  numeric column cannot appear without somebody saying what kind of number it is.

A table nobody has claimed yet is parked in `docs/invariants-parked.md`, with
the phase that opens it and a line saying why it waits. A table is claimed or
parked, never both, and moving a table out of a module's list moves its rules
to the parked file or fails the build.

### The three buckets and the marker

`held` is the bucket that needs proof. Every held rule has a test under the
module's own `tests/` that tries to break it, marked with a comment the check
greps for:

```rust
// invariant 550
#[tokio::test]
async fn a_manager_chain_cannot_form_a_loop() -> Result<()> {
```

A marker in another module or in the platform does not count for this one.
One marker may carry two numbers, because the list has near-duplicates and a
second empty test is worse than an honest pair.

### The check

`just module check <key>` runs the counting (`src/platform/tests/invariants.rs`)
and the boundary scan of contract rule 10 (`module_boundary.rs`), and prints
the split — held, later, refuted, of how many owed. With no key it runs every
module, the platform and the example module. It refuses:

- a rule owed and in no bucket;
- a rule in two buckets;
- a held rule with no marker;
- a `later` that is neither a phase nor a module, and a `refuted` that is a
  phase in disguise;
- a table both claimed and parked;
- a numeric column missing from `quantities`.

## What it proves, and what it does not

**Claiming proves completeness, never correctness.** The check can say that
every rule is somewhere and that every held rule has a test with its number on
it. It cannot say that the test tests the rule. A test named after a rule that
asserts something weaker passes the check, and it did, more than once, in this
phase.

Three things stand where the check cannot:

1. **Mutation, by hand.** A new test is not trusted because it is green; it is
   trusted when turning the rule off turns it red. The phase-2 modules did this
   for every rule that matters — the reporting-line race goes red in its first
   round without its collision key, the directory test goes red when both of
   its allow-lists are widened — and the ones that did not go red were found
   that way. This is a practice, not a gate: nothing checks that it was done.
2. **The rehearsals.** `scripts/rehearse/` runs the product for real — two
   servers on one database, the HTTP door, a restart — and ends in counted
   assertions. The process lens of an audit (`docs/audit-lenses.md`) reads
   them, because a rule that holds in a unit test and fails over the wire is a
   rule that does not hold. `never-negative` and `four-eyes` each found a defect
   no unit test could see.
3. **The second reader.** The rule list itself was written by agents and is
   wrong where nobody checked it. The verified domains were read back; the
   light run was not. A module that claims a row from the light run reads the
   legacy test first, and corrects the row when it said more than its test did.

## Consequences

- A rule cannot be dropped by forgetting it. It can still be dropped by
  refuting it, which is visible in review and in the printed split.
- The split is a number an audit can compare across phases; a module whose
  `later` grows while its `held` does not is a module deferring its work.
- Nothing here proves that a held rule holds under concurrency. Contract rule
  10's written two-writers argument and the rehearsals do that, and ADR 0014's
  idiom 12 is why it cannot be left to the check.
