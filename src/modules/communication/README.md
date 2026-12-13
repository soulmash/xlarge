# communication

The announcement board (spec 128): announcements for everybody, a
department or a team, from a day until a day; pinned ones on the first
screen; a receipt the first time somebody of the audience opens one; the
audience told once, on its first day.

| | |
|---|---|
| Edition | community |
| Group | organisation |
| Depends on | partners; uses employees, departments and teams for the audience |
| Schema version | 3 |

## The rules the database keeps

- An announcement for everybody names nobody; one for a department or a
  team names it. It ends on or after it begins; every write names the
  version it read; it is never deleted.
- A receipt is one row an announcement and an account, its id both.

## The rules the code keeps

- The audience is read when it is shown, never copied: a person's
  department through employees' door, a team's members through teams'.
- The words and days change only before the first day; the pin while it
  runs; after, it is withdrawn. Who wrote it never changes.
- The hourly `communication.tell` tells each audience once, on its first
  day; the writer and a manager see who has read it.

## Screens

The board, one announcement, who has read it, and the pinned card on the
first screen.

## Tested

`tests/rules.rs` and `src/apps/web/tests/announcements.spec.ts` (at a
phone's width and a laptop's).
