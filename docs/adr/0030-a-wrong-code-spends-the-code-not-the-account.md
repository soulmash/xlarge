# 0030 — a wrong code spends the code not the account

**Status:** accepted
**Date:** 2026-09-29
**Relates to:** the ADRs this one builds on, amends or replaces, by number. "None" if
it stands alone. A decision that quietly reverses an earlier one, without the earlier
one saying so, is how a rulebook stops being one.
**Measured on:** xlarge-platform at this revision on SurrealDB 3.3.0 in memory, 2026-09-29 (`tests/identity.rs`, `five_wrong_codes_spend_the_code_and_not_the_account`); the lockout itself was reproduced end to end in Yerly's door the same day.

## Context

A wrong password counts against the account, and the fifth in a row locks it for fifteen minutes: without that, guesses are unlimited. A wrong code was counted the same way, on top of the code's own limit of five guesses. In a product with open registration (Yerly, 2026-09-29) that meant anybody who knew an address could lock its owner out for fifteen minutes with five wrong codes, over and over, from anywhere.

## Decision

A wrong code spends the person's live codes and nothing else. Five wrong guesses delete every live code, and the person asks for a fresh one, which only their mailbox receives; the account's failure count and its lock are the password's alone. `sign_in_at_the_door` still says whether an attempt locked the account, and for a code that is always no.

## Consequences

A stranger can spend a person's outstanding code, and that is the whole of it: the next code is theirs alone, and the door's per-address refusal counter bounds how often a stranger can even try. A product that wants a harder line on codes counts refusals at its own door, as Yerly does. An account locked by passwords still refuses a code, as before.
