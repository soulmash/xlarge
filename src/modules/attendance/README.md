# attendance

Leave, shifts, the roster, handovers and the time clock (spec 112), for the
people who sign in.

| | |
|---|---|
| Edition | community |
| Group | organisation |
| Depends on | nothing |
| Schema version | 8 |

## The rules the database keeps

- A leave request is asked, then approved, refused or withdrawn once; it ends
  no earlier than it starts and is never deleted.
- A person is on one shift a day (the roster row's key); a shift's name is
  one.
- A handover is acknowledged once.
- A clock line is never changed or deleted, and put right once.
- Every change of a request moves its version by one.
- A resource calendar names a person, a work centre, or the workspace, and
  only one of those. Its hours are the spans of each weekday, less the
  lunch, in its time zone. A flexible calendar counts its hours a day on
  those weekdays instead. Leave on the calendar removes those hours.
  Asking for leave, and a clock week with no roster, count from that
  calendar. With none, the workspace's working days stay Monday to Friday
  unless the owner changed them.
- A work row is a day, a type and hours, drawn from the roster, approved
  leave and hours logged on a project. A day that overlaps is marked. The
  row is not pay, and payroll does not read it.
- A statutory annual-leave grant is unique for its person and hire anniversary,
  is never deleted, and keeps its completed service, age band, base days, age
  minimum, final days, author and source. The grant, annual allocation and annual
  balance are written in one transaction. Allocation and balance days are added
  to what is already there, never replaced; approved leave is untouched.

In Rust, with the reason: no two live requests of a person overlap, and one
clock-in is open at most — rules over several rows, held by moving the
person's own row first in each transaction (`attendance_turn`), which the
database cannot say as one assertion.

## Statutory annual-leave entitlement

`entitlement` is the pure Turkish annual-leave policy in spec 205. Service is
counted from the recorded hire date and a grant is due only on its anniversary:
one through five completed years grant 14 days, six through fourteen grant 20,
and fifteen or more grant 26. The fifth anniversary therefore grants 14, the
sixth 20 and the fifteenth 26. No monthly or pro-rata entitlement is calculated.

An employee aged 18 or younger (before the 19th birthday) or aged 50 or over on
the anniversary receives at least 20 days; this minimum never reduces the
26-day band. The calculation uses the recorded birth date. A missing birth date
returns an explicit incomplete result, never an assumed age. A 29 February hire
anniversary falls on 28 February in a common year and on 29 February in a leap
year. Worked-date unit tests cover the band boundaries, the days around the 18th
and 19th birthdays, the 50th birthday, missing information and leap-day hires.

The daily `personnel.annual_leave` job and an administrator's manual run both
call `personnel.accrue_annual` for the workspace's current day. Only anniversaries
due that day are granted; activation creates no historical rows. Personnel composes
the run through the three modules' published doors: employees supplies hire dates,
personnel supplies birth dates, and attendance calculates and writes the grant. A
missing hire or birth date is returned as needing information.

Missed years are explicit: `personnel.preview_annual_catch_up` shows every grant
from a stated first unaccrued anniversary through today, and
`personnel.catch_up_annual` applies that selection. The unique person/anniversary
record makes retries and overlapping daily, manual and catch-up runs idempotent.
Each durable `leave_accrual` row records the calculation and whether its source was
daily, manual or catch-up; the birth date is not copied. Integration tests prove
retry and concurrency behaviour and preserve existing allocations, balances and
approved leave.

The HR history opens the recorded calculation, source, author and effective day
count for every grant. `leave_accrual_correction` holds one explicit correction
or withdrawal per grant, with its reason and author. Its write and the additive
allocation/balance adjustment share one transaction. Neither the original grant
nor its correction can be deleted, and a later due run cannot recreate a
withdrawn anniversary.
