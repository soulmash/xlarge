# ohs

Occupational health and safety (spec 115): incidents and near misses
reported by anybody who signs in, investigated by whom a manager names,
their causes written and their actions opened as work orders, closed when
every one is done; who was hurt and how read by the health readers the
owner names alone; and the risk register, scored before and after its
controls, banded and reviewed on a cycle.

| | |
|---|---|
| Edition | community |
| Group | quality |
| Depends on | employees, departments; uses work_orders |
| Schema version | 3 |

## The rules the database keeps

- An incident moves reported → investigating → actions → closed, and closed
  back to investigating; never deleted.
- A risk's likelihood and severity are 1 to 5, its cycle 1 to 120 months; a
  review is never changed or deleted.
- The health readers are each one account once.
- A staff card's health card (spec 118) holds its blood group, one of the
  eight; never deleted; written at the version read, by a health reader
  alone, and erased with the person.

## The rules the code keeps

- Who was hurt and how is shown to a health reader alone, the owner too only
  if named; marked personal on every action that carries it, so the chain
  never holds it; the list of readers is changed by the owner alone.
- An incident closes only when every linked work order is closed or
  cancelled, at the version read; an action added at once moves the version.
- A risk's review moves its next review a cycle on; due within a week, its
  owner is told once (`ohs.review_due`).
