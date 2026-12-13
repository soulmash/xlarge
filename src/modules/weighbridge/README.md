# weighbridge

Weighing tickets (spec 127): numbered KNT-2026-0001, a vehicle's plate, a
partner and a product where named, in or out; the first and the second
weight in grams or kilograms, with whole grams stored; deleted only by a manager,
softly, with the reason.

| | |
|---|---|
| Edition | community |
| Group | daily work |
| Depends on | partners; uses products |
| Schema version | 4 |

## The rules the database keeps

- A ticket belongs to its creator's company and uses that company's number
  series. Identical plates and numbers stay separate, and soft deletion never
  changes the boundary (spec 199).
- The first weight is as typed; the second is typed once; a deleted ticket
  is kept as it is, with who deleted it and why; nothing is removed, so a
  number is never used again.

## The rules the code keeps

- In unless said; grams or kilograms up to 200,000 kilograms; whole grams are
  stored, and the net is the heavier less the lighter in the ticket's unit.
- The partner's name and the product's name are copied onto the ticket
  when it is written. Renaming either later does not change the ticket.
  A ticket from before that copy gets the name once, on the next boot.
- A scale read waits at most ten seconds. A bridge that never answers is
  `devices.no_answer`.
- Deleting is `weighbridge.admin`'s, with the reason; a second deletion
  deletes nothing and is no fault.

## Screens

The weighbridge (the tickets, in or out, searched), one ticket.

## Tested

`tests/company.rs` (two companies, raw record-session writes and migration),
`tests/rules.rs` and `src/apps/web/tests/visitors-weighbridge-energy.spec.ts` (at a
phone's width and a laptop's).
