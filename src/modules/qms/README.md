# qms

Corrective and preventive actions (spec 100), internal audits, management
reviews and the risk register (spec 101), quality objectives, satisfaction and
the signed annual quality report (spec 102). One CAPA per source; it closes
only once its actions are done and its effectiveness is recorded.

| | |
|---|---|
| Edition | community (the core's since spec 207 step 3.C) |
| Group | quality |
| Depends on | `quality`, `esign`; uses `trainings` where the workspace has it |
| Schema version | 8 |

It came from the old commercial tier with amendment 1 of spec 207 ("what two
or more verticals can use belongs to the core"), which amends ADR 0027: `qms`
joins `quality` in the core, and the two stay two modules. `quality` keeps the
daily records (checks, nonconformities, incidents, complaints); `qms` manages
the system around them.

## How it reaches quality

Through a hook (`qms.follows_a_failing_check`, after `quality.record_check`),
three fills on quality's screens (`qms.on_nonconformity`, `qms.on_incident`,
`qms.on_complaint`) and quality's published door: a record's title, the
nonconformity a check or a result opened, quality's own `capa_opened` mark,
and the complaint counts a review and the annual report copy. It reads none
of quality's tables (contract rule 10).

## What a vertical wires

- **A result out of specification.** Quality opens the nonconformity from a
  vertical's event; the core subscribes to no vertical's event, so the
  vertical's glue calls `bridges::follow_result(ctx, result)` after quality's
  subscriber to open its one CAPA. With none, a person opens it from the
  nonconformity.
- **Whose report a customer rates.** `qms.rate_report` asks the lookup
  `qms.owner_of_report` (`{ id }` → the customer's partner id). The community
  server answers none, so no report can be rated there.
- **Its standard's audit clauses.** The bank is sown with the ISO 9001:2015
  clause headings; a vertical adds its own standard's with `qms.add_question`.

## Tested

`tests/it.rs`: one CAPA per source and the second open points at the first;
a CAPA closes only after its actions and its effectiveness; the six cause
categories once each; a failing check opens one CAPA and a pass none; a
result followed by a vertical opens one; an overdue action rings its person
and then the manager. An audit from the bank, two findings, one CAPA opened
once; a finalised review keeps its inputs; a risk's score, band and review
day; objectives by period; the satisfaction trend, and a rating refused until
a stand-in answers `qms.owner_of_report`; the annual report made, signed with
esign's published `sign_bytes` and frozen.

The web walk `src/apps/web/tests/qms-report.spec.ts` (from the tier's
`walk-qms-102.spec.ts`) writes an objective, a survey answer and the year's
signed report at a phone's width and reads them at a laptop's.
