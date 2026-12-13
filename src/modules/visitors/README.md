# visitors

Reception's visitors (spec 127): expected for a day, checked in and out with
the server's time, or cancelled while expected; who is in the building,
read; and a visitor's name, company, purpose and note erased by the nightly
sweep the owner's days after their day (90 unless said, 180 at most). No
copy of an identity card, nor its number.

| | |
|---|---|
| Edition | community |
| Group | organisation |
| Depends on | nothing; whom they visit is an account |
| Schema version | 1 |

## The rules the database keeps

- A visit is expected, then in, then out; or cancelled while expected;
  every write names the version it read; it is never deleted.

## The rules the code keeps

- A check-in, a check-out or a cancellation from any other state changes
  nothing and says so (`visitors.not_now`); a change of words never moves
  the state.
- Whom they visit is told on check-in, without the visitor's name, which a
  notice would keep past the sweep.
- The nightly `visitors.sweep` erases the personal fields of every visit no
  longer in the building whose day is the keeping period gone.

## Screens

Visitors (today's, in the building, expected, all; the owner's keeping),
one visit.

## Tested

`tests/rules.rs` and `src/apps/web/tests/visitors-weighbridge-energy.spec.ts` (at a phone's
width and a laptop's).
