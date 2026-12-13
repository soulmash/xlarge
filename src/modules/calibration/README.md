# calibration

Which instruments are under calibration control, every reading ever issued for
them, and **the hard entry gate of phase 3**: a laboratory result is entered
only against an instrument whose calibration is current on the day.

| | |
|---|---|
| Edition | community |
| Group | master data (shown under Maintenance and calibration) |
| Depends on | equipment (the one register of instruments) |
| Schema version | 2 |

## The gate

`calibration.lock_status` (and `published::lock_status` for another module's
Rust) answers one question — may this instrument be used for a measurement on
this day — with one of three answers, never an error for a "no":

| Answer | When |
|---|---|
| **allowed** | the programme is active and its reading in force passed, was calibrated on or before the day, and is due on or after it — with the programme, the reading and its revision, so a result can record which calibration it was measured under |
| **denied** | with a code: `no_such_equipment`, `instrument_archived`, `retired`, `missing` (under control, never calibrated), `failed`, `not_yet_valid`, `overdue` (with the due day), or `parent_not_usable` (an enrolled instrument it is part of is not usable, with that instrument's code) |
| **not configured** | nobody ever put the instrument under calibration control |

**Not configured is not permission.** `Lock::permits()` is true for *allowed*
alone, and a result must ask it: an instrument nobody enrolled is an
instrument nobody knows to be in calibration.

**The gate reads the day, never a stored state.** There is no "valid" to go
stale and no nightly job to forget: the due day is compared with the
workspace's day (ADR 0014, idiom 19) when somebody asks. The due day itself is
still in date; the day after is not.

**Inside a caller's transaction.** The action is a plain query. A caller that
must hold the gate at its commit writes an event of its own over the fields
this module publishes (`[publishes]` in `module.toml`) and judges them as
`published::judge` does; `the_lock.rs` proves that shape against every case of
the judgement, and that the caller's other writes in the same transaction
share the refusal. Phase 3's result entry did not need it: a result reads
calibration and writes nothing calibration reads, so the order of the two
writes cannot change the answer, and it asks `published::lock_status` just
before it writes — recording the reading that allowed the instrument.

**What a picker offers.** `calibration.usable` lists the instruments a
measurement may be taken with today — active, a passing reading in force that
has started and has not run out, not put away — for the result screen's
instrument box, so a person is not shown one the lock would refuse. It does
not walk the parts tree; the lock at entry does.

## The reading in force

A reading is recorded from its certificate: the day it was calibrated, the day
it is due (left out, the calibration day plus the programme's interval), pass
or fail, and the certificate number. It is kept whatever its day, and becomes
the reading in force only if it was calibrated **no earlier than the one in
force** — an old pass certificate typed in late does not replace a newer
failure. The decision is made inside the write, and the schema refuses the
same move from any writer (`calibration.older_than_current`). The record form
carries an idempotency key, so repeating one submission adds no second reading.
Certificate numbers are at most 200 characters; notes and revision reasons are
at most 2,000.

A reading is never changed or deleted. A wrong certificate is **re-issued**: a
new revision that names the reading it revises and says why, which takes its
place as the reading in force only if that one was in force.

## Programmes

At most one active programme per instrument. A programme is retired for good,
and an instrument once under control answers `retired`, never "not
configured". Every reading writes the programme's row, which is where it meets
a retirement written at the same moment: one of them waits for the other.

## The bell

The module sows one alert when a workspace is granted it: a reading in force
that has run past its due day, once per reading, for the managers. The bell
announces the rule; the gate enforces it.

## Not here

The certificate document and reference standards (phase 7, enterprise), and
instrument channels (year two). Refusing a laboratory result against a
closed gate is `lab_results`': result entry asks `published::lock_status` just
before it writes and records the reading that allowed the instrument (above).

## What is due

"Due soon" lists every instrument in the programme whose reading runs out
within thirty days of the workspace's day, or already has, soonest first. The
seeded warning `calibration.due_soon` tells the managers a week before a
reading runs out, once per reading; it is declared rather than sown
(`notify::ensure_rule`), so a workspace made before it has it too, and one that
turned it off keeps it off. An instrument's results are listed by
`lab_results` ("Instrument use").

## Bookings

Booking an instrument is `equipment`'s; whether it may be used on a day is
this module's lock. So the check is this module's before-hook on
`equipment.book` (`calibration.a_booking_starts_in_date`, spec 034): where
calibration is granted, a booking that starts on a day the lock denies the
instrument is refused with the lock's own code and due day, read on the
booking's first day where the workspace is. One that starts in date and runs
past the due day is booked, and the measurement taken after it is refused at
entry. An instrument nobody put under calibration is booked. Without the
module granted no check runs. The hook runs before the write and outside its
transaction: a reading recorded or a programme retired between the two is not
seen, which by day matters only at midnight.

And a warning that refuses nothing, hung in the bookings screen (ADR 0025):
`calibration.due_in_bookings`, the live bookings of the coming thirty days
whose instrument is in calibration when the booking begins and falls due
before it ends, read through what `equipment` publishes
(`published::coming_bookings`).
