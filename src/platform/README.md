# platform

What every module stands on: the tenant and the person (`context`), the one
door (`registry`), the chain (`audit`), numbers, files, jobs, alerts, approvals,
formulas and loading a spreadsheet. The contract a module keeps with it is
`docs/module-contract.md`; this page covers what that document does not.

## Who the database is talking to

A workspace is its own database, and a request is answered through a user
defined inside that database (`Db::tenant`), not through the server's own. The
database then refuses the rest of the namespace for it: another workspace reads
as empty even inside one query stack, and a sign-in against it fails. ADR 0023
has what was measured and what an editor may still do.

`Db::tenant_as_server` is the other hand, for the work a workspace's user is
refused: making and removing its database, applying a module's schema (a
`DEFINE SEQUENCE` is refused), and writing a takeout back. Anything new wants
`Db::tenant`; a caller that reaches for the other one is saying out loud that
it is stepping outside one workspace.

Accounts and credentials remain workspace-owned. In a workspace with several
companies, `identity::list_users` and `identity::list_users_page` return only
accounts sharing an allowed company through `company_member` (spec 199). A
shared account appears in each of its companies, and a membership change is
read on the next request. A one-company workspace keeps its original implicit
membership. The company record session still cannot read or write `app_user`.

## Import

Loading a spreadsheet of records (the customers, products and staff a
laboratory arrives with) is the platform's, not a module's: it acts through
each module's own form and action, so what a workspace may load is exactly
what it may make by hand (`src/platform/src/import.rs`).

- **One job per file.** `imports.start` is the check: it reads the file,
  matches its columns to the fields of a form marked `import = true`, and
  writes the job and one status row per spreadsheet row, waiting or failed
  with the reason on its field. It writes nothing to any target.
- **Each row through its owner's own action, as the person.** `imports.commit`
  sends a bounded batch of waiting rows through the registry under the
  importing person's context: the same permission, entitlement, hooks, schema
  rules, unique indexes and audit entry as a row typed into the form. A row
  refused is that row's status, with the action's own code and the field it
  concerns — never the cell itself; the rest go on. **A deliberate reversal**, decided
  2026-09-19: the roadmap said "one transaction per job"; it is one
  job per file, one transaction per row. A thousand rows with three wrong ones
  load 997 and list the three by row number. The previous system also went row
  by row, but wrote its job last, kept the rows only in the request and could
  not resume.
- **It resumes.** A row is claimed (waiting to sent, on its own key
  `[job, n]`) before its action is called, and settled after. A row still
  sent five minutes later is `unknown` and never sent again: at most one row
  per crash for a person to check. A server error is `unknown` too and stops
  the step. A step runs to the end of its batch even if the caller goes away.
- **It keeps no row's content.** The file is an attachment, re-read against
  its checksum on every step and removed when nothing is left to send or the
  job is given up (`imports.cancel`) — including a check in which every row
  failed, which is over the moment it is made. An employee file carries phone
  numbers, so a refused row keeps a code and a field and not the cell that was
  refused; the person reads the cell in their own file, at the row number the
  problem names. A file kept by law is refused at the door, because the import
  would have to remove what the law says to keep. The same file for the same
  action twice is refused by a unique index and not only by a read, so two
  people pressing the button at the same moment cannot load it twice; a job
  given up lets its file be loaded again only when it made nothing **and left
  no row nobody can account for** — a row settled `unknown` may well have been
  written, so it holds the claim exactly as a sent one does. Where two jobs are
  reading one upload, the file goes when the second of them lets go, decided by
  asking again after the release is committed rather than before, because this
  database answers a transaction from the snapshot it began with and each job
  would otherwise see the other still holding it.
- **What a file may be.** CSV, UTF-8 or Windows-1254 (Turkish Excel's own
  save), separated by commas, semicolons or tabs, a header row, at most 10,000
  rows. A column is known by its field name or its label in any language; a
  mapping given once is used again for the next file of the same kind. Days
  written `15.01.2026` and, in a semicolon file, decimal commas are read the
  way that Excel writes them. Rows are numbered as the spreadsheet numbers them.

The Imports screens (`imports.new`, `imports.jobs`, `imports.job`) choose the
file with the catalog's file box, check it, and load it from the job's screen
with one press.

Not yet: updating existing records; one file referring to its own rows
(positions first, then employees, as two files).
