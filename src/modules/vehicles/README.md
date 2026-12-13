# vehicles

The fleet (spec 114, spec 197): vehicles with their plate, make, model,
year and chassis number; on the road, in service or retired; one driver
at a time, with the history kept; the logbook of fuel, maintenance and
inspections, each with its odometer; and the next inspection on the month
and on the bell a week before.

| | |
|---|---|
| Edition | community |
| Group | organisation |
| Depends on | employees; uses assets |
| Schema version | 5 |

## The rules the database keeps

- A plate is one of a plate, folded and without its spaces.
- A year is between 1900 and 2100; an odometer is not below nought and
  never goes back.
- A capacity, in kilograms or cubic metres, is above nothing. None means
  it has not been said.
- A chassis number is at most 40 characters. None means it has not been
  said. A blank clears it. A vehicle registered before the field has none.
- A vehicle moves on the road → in service and back, and to retired from
  either; retired is final.
- A logbook entry is never changed or deleted; fuel has its litres.
- A driving ends no earlier than it started, and ends once; nothing is
  deleted.

## The rules the code keeps

- Every logbook entry moves the vehicle's odometer forward in its own
  transaction, only where it is not below the last: the vehicle's row is the
  guard (`just rehearse fleet`).
- A driver is changed at the version read, ending the one before.
- An inspection names when the next is due, which is on the calendar and
  rings the vehicle's manager's bell a week before, once a due day (the
  alert rule `vehicles.inspection_due`).
