# emergency

Emergencies (spec 126): emergency plans by hazard with their steps,
assembly point and who leads them; the drills held, as written; the
contact book; and the crisis centre, live.

| | |
|---|---|
| Edition | community |
| Group | quality |
| Depends on | nothing; uses ohs, calibration and stock for the crisis centre |
| Schema version | 1 |

## The rules the database keeps

- A plan is never deleted, put away instead; every write names the version
  it read. A drill is kept as written.
- A figure's thresholds are one row each, set again in place.

## The rules the code keeps

- A plan's next drill is due its interval after the last drill (or after
  the day it was written); a drill logged for an earlier day never moves it
  back; the last drill's day is read from the drills.
- A plan whose drill is overdue rings the managers' bell once for that due
  day (`emergency.drill_overdue`), and the drills due are on the month.
- The crisis centre reads each figure through its module's door
  (`ohs::published::open_incidents`, `calibration::published::out_of_calibration`,
  `stock::published::below_reorder_point`) where the workspace has it; a
  figure that fails is shown as one, the rest whole; the owner's thresholds
  colour each, 0 colouring nothing.
- The minute's job (`emergency.watch`) rewrites the board's one row when
  its figures change; the board's screen follows that row (spec 032),
  opened on it from the menu (`subject = "the"`).

## Screens

The crisis centre, the plans, one plan with its drills and contacts, and
the contact book.

## Tested

`tests/rules.rs` and `src/apps/web/tests/emergency.spec.ts` (at a phone's
width and a laptop's).
