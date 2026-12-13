# departments

The parts a workspace is divided into: Quality, Production, Laboratory. An
employee belongs to one, a document is owned by one, an announcement is
addressed to one. It holds no numbers and computes nothing, which makes it the
second-smallest module here and a reasonable second one to read.

| | |
|---|---|
| Edition | community |
| Group | master data |
| Depends on | nothing |
| Schema version | 3 |

## What it holds

A department has a **code** unique inside the workspace (`QA`, `PROD`, `LAB`), a
**name**, an optional **description**, and an **archived** flag that says
whether it has been put away.

## The rules the database keeps

- **A code is unique per workspace**, stored upper case, so `qa` and `QA` are
  the same department however they were typed. A tenant is a database
  (ADR 0007), so the index is simply unique — no composite key, no predicate to
  forget. Archived rows are in the index too: a code that has been issued stays
  issued, because reissuing `QA` to something else would make two different
  things read the same on every document that already names it.
- **A code cannot be changed once it has been issued.** `READONLY` in the
  schema. Other modules and printed documents point at a code, and moving it
  would silently change what they mean. A department whose code was wrong is
  archived and a new one is made, which leaves the old documents saying what
  they always said.
- **A code and a name are not blank,** and a code is at most 24 characters.
  Names are trimmed by the database and limited to 200 characters; descriptions
  are limited to 2,000 characters. Schema version 3 trims existing names and cuts
  only characters beyond those limits, without deleting a department.
- **An update carries the version it read,** and the version moves by exactly
  one. The check and the write it guards are one statement — `WHERE version =
  $version` in the same `UPDATE` — so two people saving at the same moment
  cannot both win. A write that does not move the version is refused by the
  database itself, so a later action of this module that forgets is refused too.

## Archiving, not deleting

A department that closes is on last year's employee records and on documents
nobody may rewrite, so `departments.archive` sets `archived = true` and leaves
the row where it is. It drops out of the ordinary list and is still in the one
that asks for archived rows (`docs/invariants.md` 557). `departments.restore`
is the mirror, because an archive nobody can undo is a delete with extra steps.

There is no delete action at all — not a delete that refuses, an absence. And
since schema version 2 the database refuses a `DELETE` from anybody, because an
employee's card links here and a department that vanished under it would leave
the card pointing at nothing.

## An update changes what it named, and nothing else

The previous system's update wrote every column from the payload, so an update
that did not repeat the description erased it, and the person who lost the text
had no way to know (`docs/invariants.md` 505). This module refuses to inherit
that. The payload is read with three answers per field rather than two:

| The caller sent | What happens |
|---|---|
| nothing | the stored value is kept |
| `null` | the stored value is cleared, because they said so |
| a value | it is replaced |

The difference lives in the type (`model::Change`), so it is settled before any
query is built: there is no code path in this module that writes a column nobody
named. Clearing is still possible; it simply has to be said out loud.

## Its screens

The list opens with a button to add one (`departments.form`, which also loads
a spreadsheet of them), a button to every department including closed ones
(`departments.closed`), and a row opens the department (`departments.department`,
spec 009). There its name and description are corrected by clicking them, one
at a time at the version the screen read; the code is only read. Closing and
reopening are offered in turn, by what the department says, and its history is
read back from the audit chain.

The department's screen has a slot, `people`. When the workspace has
`employees`, that module hangs in it who heads the department and who is in it
(ADR 0025): the cards are its own, so it reads them, and this module still
knows nothing of people.

## What it publishes

| Action | What it does |
|---|---|
| `departments.create` | Add one |
| `departments.list` | A page, without archived rows unless asked |
| `departments.update` | Change the name or the description, at a version |
| `departments.archive` | Close one without removing it |
| `departments.restore` | Reopen one |

Another module never reads this table (contract rule 10). What it may have is
published: `published::by_code` and `published::by_id` turn a code or an id
into the department it names, including whether it is closed, and
`departments.code`, `departments.name` and `departments.archived` may be read
through a link. `employees` uses the code and the name.

## Not here

Which employee belongs to which department, and the rule that an employee's
department name comes from the department row rather than being copied onto the
employee (`docs/invariants.md` 489 and 516). That is `employees`', because it
is a column on a card. So is who heads a department (spec 009): a department
names its head through the head's own card, because a department that linked to
a card would make this module depend on the one that depends on it.

A parent department, a cost centre. Each is a real thing somebody
will want, and each belongs to the module that has a reason for it — a parent
department is an org chart, and an org chart is `hr`'s.
