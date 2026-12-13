# meetings

The register of meetings (spec 124): numbered, with who attends, an agenda
and the minutes; planned, then held with its minutes or cancelled with why;
on the month with every other dated thing; and the action items decided in
them, each with a person and a due day, closed, reopened and deleted while
open, overdue on the person's bell once.

| | |
|---|---|
| Edition | community |
| Group | organisation |
| Depends on | nothing; who attends and who does an item are accounts |
| Schema version | 4 |

## The rules the database keeps

- A calendar event is a span of time with an optional daily, weekly or
  monthly repeat, written and read as an iCalendar file. An invited person
  accepts or declines. It stores no amount.
- A meeting moves planned → held (with its minutes) or planned →
  cancelled, never back; every write names the version it read; it is
  never deleted. Who attends is each account once.
- A meeting may name the deal it was planned from (spec 196), as a plain
  record id. A meeting with none is a meeting like any other; the deal asks
  through the port CRM declares, and this module answers it (ADR 0050).
- An action item is closed with its day and reopened with the day cleared;
  it is deleted only while open.

## The rules the code keeps

- Whoever organised a meeting, or a manager (`meetings.admin`'s verb),
  changes it, invites, holds, cancels and deletes an open action item; the
  person an item is given to, its meeting's organiser or a manager closes
  and reopens it (`meetings.own`).
- A meeting's open action items are counted from them each time; where an
  item stands (open, overdue, closed) is read against the workspace's day.
- Those invited, those given an item and those attending a cancelled
  meeting are told, each once; an overdue item rings its person once.

## Screens

Meetings, one meeting, one's action items (or everybody's), one action item.

## Tested

`tests/rules.rs` (a meeting of three held with two items, one closed and
reopened, one overdue on the clock and told once; a move from a stale
version; a deletion twice; two workspaces) and
`src/apps/web/tests/meetings.spec.ts` (at a phone's width and a laptop's).
