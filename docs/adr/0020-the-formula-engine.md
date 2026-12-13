# 0020 — The formula engine: exact until the decimal runs out of digits, and saying where

**Status:** accepted
**Date:** 2026-09-19
**Relates to:** 0005 (the formula engine is community), 0007 (decimal
throughout; analytical results keep full precision until the final value;
formulas are rung four of the customisation ladder), 0011 (one door), 0014 (why
a formula's validity cannot live in the database), 0021 (how the rules below
are proved).

## Context

A formula is text a workspace writes and the product works out: in phase 2 how
many kilograms one litre of a substance is; in phase 3 a method's calculation
(loss on drying, a titration); in phase 7 an uncertainty budget.

**What the previous system did.** It used `evalexpr` 11. Every variable was
bound as a float and the result became a decimal only at the end, so the "no
float noise" its own comment promised was not what it did (and
the private legacy gaps notes repeated the promise). Division by zero and a missing
variable came back as the same generic error. Nesting deep enough overflowed
the stack and took the process with it, which is why a 500-character cap was
added. An unknown rounding code silently became half-up, missing decimal
places silently became 2, and a number that failed to convert silently became
zero.

**What was ruled out.**

- **SurrealQL as the evaluator.** It would put a workspace's text into a query
  body, which contract rule 7 and the scanner refuse, and its `/` answers NaN
  for a division by zero.
- **Rhai.** Not in year one (roadmap).
- **`evalexpr` and the other expression crates** we could name. `evalexpr`
  computes in floats, as above; the others were not verified and none is in
  the build.
- **Exact fractions.** A new dependency, and a result that never ends must
  still be cut when it is stored or shown, so the cut moves rather than goes.
- **A parser library.** It does nothing for exactness, and the grammar is
  small enough to read in one sitting.

## Decision

1. **A hand-written evaluator over `rust_decimal::Decimal`**, in
   `src/platform/src/formula.rs`, with no new dependency. It parses, says
   which names and which calls a formula uses, substitutes a decimal for
   each call the caller already resolved, and evaluates what remains. It is
   synchronous and takes only a map from name to decimal — no database, no
   clock, no randomness, no input or output. A scan of its source proves
   that, by whole words, in the test
   `an_expression_cannot_loop_recurse_or_reach_outside_itself`. The engine
   does not evaluate `BALANCE`, `DEBIT` or `CREDIT`.

2. **The grammar is closed and may only grow.** Numbers, ASCII case-sensitive
   names, `+ - * /`, unary minus and brackets. A call may be added. The calls
   added for a dashboard tile are `BALANCE`, `DEBIT` and `CREDIT`, each with
   three arguments separated by commas: an account or a group, then two days
   written as quoted text `YYYY-MM-DD`. A comma or a quote anywhere else is
   still a syntax error, and any other name followed by a bracket is still
   `formula.unknown_function`. No statements, no assignment, no exponent
   notation. Capped at 500 characters and 32 levels of nesting. A formula
   stored today means the same in every later build: a function may be added,
   an existing construct never changes meaning. A formula that parsed before
   these calls existed contains none of them, so it parses to the same tree.

3. **The boundary of exactness — the one rounding the engine does, named.**
   Each of the four operations gives the exact result when it fits in the
   decimal: **at most 28 decimal places, inside a 96-bit whole number** —
   79228162514264337593543950335 once the point is taken out, about 29
   significant digits. When it does not fit, the library rounds the last kept
   place **half to even**, in all four operations, not only division.

   - **Below about 7.92 the cut is absolute.** A value keeps 28 places, so a
     value below one keeps 28 minus its leading zeros in significant digits:
     `0.0000000001234567²` keeps `0.0000000000000000000152415568`, nine
     digits. Nothing a balance or a titration reads comes close; an
     uncertainty budget squaring small numbers does. Phase 7 therefore works
     in scaled units, or adds a refusal for a result that kept too few digits
     — decided then, against this paragraph.
   - **Above that the whole number cuts first, and the cut is relative**,
     about 29 significant digits: `100/3` keeps 27 places, and
     `2 * 3.9999999999999999999999999999` is `8`. Nothing a laboratory reads
     has 29 significant digits.
   - **The order of operations can move the last place.** `1/3*3` is
     `0.9999999999999999999999999999`; `1*3/3` is `1`. Under a final half-up
     rounding to two places both are `1.00`, which is what the previous
     system's own test expected; under `Down` the first is `0.99`. A formula
     that rounds down should multiply before it divides.
   - A result the decimal could only hold as zero is refused
     (`formula.too_small`), not rounded to zero.

4. **Failure is named, never panicked, never defaulted.** `formula.empty`,
   `too_long`, `too_deep`, `syntax {at}`, `number_invalid {text}`,
   `unknown_function {name}`, `bad_call {name}`, `call_open {name}`,
   `missing_variable {name}` (asked before any
   arithmetic, so a missing input is never a zero), `division_by_zero`
   (asked before the division, because the library answers `None` for zero
   and overflow alike), `overflow`, `too_small`. The checked `add`,
   `subtract`, `multiply` and `divide` are public, and a module converting an
   amount uses them rather than the operators, which panic.

5. **Rounding happens once, on the final value, by a named `Rounding`.**
   Nothing inside an expression rounds. Significant figures arrive with phase
   3 as a form of `Rounding`, counted from the decimal's own digits and never
   through a float.

6. **The engine does not evaluate account calls.** `BALANCE`, `DEBIT` and
   `CREDIT` parse here and stop. A dashboard tile asks accounting for each
   one through the port the platform owns (`account_figures`, ADR 0050), in
   whole kuruş, and only then calls `evaluate`. Nothing wired, or an account
   the chart does not have, is unknown, never zero. Square root and
   significant figures are still later. A square root arrives first as a
   checked platform function — a bounded Newton loop over checked
   arithmetic, not the library's `sqrt`, which ends in an assertion —
   refusing a negative input and a failure to settle, and then as a grammar
   function.

7. **What phase 3 is not prevented from doing.** Input sources are
   lab-results' own; the engine only ever receives a map. Validation at
   definition time is `parse` plus `variables()` against the declared inputs.
   Freezing stores the text, the inputs and their sources, and the raw and
   rounded values, and never recomputes a stored result. A formula that reads
   another is not in the grammar; lab-results resolves them in order with a
   cycle check, and the engine does not change.

## The proof in phase 2: a derived unit conversion

A product counted in one unit may name **one unit of another kind** and a
formula with no names in it saying how many of its own unit one of those is:
a drum of acid kept in kilograms, received in litres, `1.84`. That is a
property of the substance — a density — and it is a different thing from a
unit conversion, which never crosses a kind (`quantity.rs` and `uom` both say
so, and still do): kilograms and litres remain two kinds; this product says
how its own litre weighs.

- **A formula with no names cannot express `qty * qty`**, so every such
  conversion is proportional by construction. The database refuses a letter
  in it; Rust refuses one that does not give a positive number.
- **Stock converts a quantity typed in another unit before the move is
  written**, so the ledger stays in the product's own unit, and cuts the
  converted quantity to **six decimal places, half to even, at that one
  place** (decided 2026-09-19). Six places of a kilogram is a
  milligram. Keeping every digit was refused: a formula of `1 / 3` would book
  three litres as `0.9999…` kilograms, and the kilogram that really arrived
  could never be issued.

## Consequences

- A decimal comma is refused and the refusal says where; the Turkish words
  tell people to write a point.
- `Money` and `Quantity` still add with operators that can panic; they move to
  the checked functions when they are next touched.
- the private legacy gaps notes is corrected about the previous engine and floats.

## What this cannot do yet

Square roots and significant figures; the engine does not work out
`BALANCE`, `DEBIT` or `CREDIT` itself; more than one other-kind unit per
product; a screen for setting a conversion; the purchase order line's half
of rule 242, which arrives with purchase.
