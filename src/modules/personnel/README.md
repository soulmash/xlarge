# personnel

The personnel card (spec 118): what a staff card does not keep — a work
e-mail, the birth day, an emergency contact, the schools somebody went to,
notes and a photo — read and changed by the person themself and by HR alone;
the coming week's birthdays on the first screen; and an emergency contact
cleared once its person has left. The decision of 2026-09-18
kept these off the staff card for a module with an access rule and a
retention of its own; the blood group is health data and is occupational
health's (`ohs`).

| | |
|---|---|
| Edition | community |
| Group | organisation |
| Depends on | employees, attendance |
| Schema version | 2 |

## The rules the database keeps

- One card a staff card, keyed by its id; never deleted; every write names
  the version it read.
- A work e-mail is an address, a birth day a calendar day, an emergency
  phone a phone; a school has a name and a year between 1900 and 2100.

## The rules the code keeps

- The person themself and `personnel.admin` (managers and the owner) read
  and change a card; anybody else is shown nothing, whatever their role.
  The notes are `personnel.admin`'s alone.
- Only the fields sent change, an empty one cleared; a birth day is not
  after today.
- An emergency contact is not written for somebody who has left, and the
  nightly `personnel.tidy` clears it once they have.
- The birthdays of the coming seven days are the names and the days, never
  the year; cards that have left are not among them.
- Attendance's statutory leave calculation reads birth dates through
  `published::annual_leave_birth_days`. It keeps only the derived age band in
  the grant explanation, not a copy of the birth date.
- The daily `personnel.annual_leave` job and `personnel.accrue_annual` grant the
  day's due anniversaries through attendance's published writer. Both require
  `attendance.admin`; the scheduled system principal carries that authority.
  `personnel.preview_annual_catch_up` and `personnel.catch_up_annual` make missed
  years an explicit, repeatable administrative selection. The HR screens list
  today's due grants and missing information without writing, reopen a selected
  catch-up preview, and show each grant's calculation, history and correction.
  `personnel.correct_annual` corrects or withdraws a grant with a reason through
  attendance's append-only writer.
- Every field is personal (`[[personal]]`, of the staff card): erased with
  the person, the photo with them, an attachment of the platform's about the
  staff card, kept without its metadata.

## Screens

The personnel card on a staff card's screen (HR), **My personnel card** (the
person themself) and **Birthdays this week** on the first screen. **Annual leave
accrual** combines due work and history; its catch-up preview and grant-detail
screens explain a selection and provide the explicit correction form.

## Tested

`tests/rules.rs` (the person and HR alone, the notes, only what is sent, the
schools, the coming week by day, the emergency contact after leaving, two
workspaces), `tests/annual_leave_205.rs` (due grants, retry, concurrency,
previewed catch-up, preservation, explanation, correction and withdrawal),
`src/apps/server/src/personnel_walks.rs` (erasure and the blood group),
`src/apps/web/tests/personnel.spec.ts` and
`src/apps/web/tests/annual-leave.spec.ts` (the HR workflow in tr/en/de at a
phone's width and a laptop's).
