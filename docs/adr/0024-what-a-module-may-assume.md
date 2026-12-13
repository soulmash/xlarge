# 0024 — What a module may assume, and what the platform stops adding

**Status:** accepted
**Date:** 2026-09-21
**Relates to:** 0009 (a module is a folder), 0011 (one door, one check, one
chain), 0014 (how a rule is kept in the database), 0021 (how a rule is proved
here), 0023 (a request signs in as the workspace it answers for). Written at
the end of phase 2, with nine modules built and phase 3's laboratory modules
next.

## Context

Phase 2 existed to find out what a module needs from underneath it. Nine
modules were built against the platform — `uom`, `departments`, `partners`,
`products`, `employees`, `stock`, `equipment`, `calibration` and the example
`module-hello` — and each one that needed something new got it: the approval
primitive, number series, the alert rules, the job runner, files, the formula
engine, the import job, paging by the key a list sorts on.

Phase 3 is different. Its modules — samples, methods, results — are the point
of the product, and they are where the maintainer's six-month target is won or
lost. If the platform keeps growing underneath them, each of them is built
against a moving floor, and the ones built first are the ones that rot.

So the floor stops moving, and this ADR says what it is.

## Decision

**A module may assume everything in the list below, and the platform adds a
tenth extension point only through an ADR of its own.**

What a module gets, and does not build for itself:

| It needs | The platform gives it |
|---|---|
| a caller, a workspace, a clock, a timezone | `Ctx`, and `ctx.today()` for a rule that compares days |
| one door for every act | `Registry::call`: permission, entitlement, hooks, input type, audit entry |
| a record of what was done | the chain, verified by `audit::verify`, with personal fields recorded as changed and never quoted — and, since 2026-09-21, a pass that changed nothing may say so and leave no entry (ADR 0011) |
| tables, and a way to change them | `schema::apply`, versioned per module, applied again on every boot — and a `-- recompute` section in the same file for what a changed definition leaves stored |
| rows a new workspace starts with | `seed::once`, which does not put back what somebody deleted |
| a list a person can walk | `page::read`, by the key the list sorts on, never an offset |
| a number that must not repeat | `series`, per workspace and per period |
| a file | `files::attach/read/remove`, with a retention class |
| work that outlives a request | `jobs`, claimed and settled, resumable after a crash |
| something to tell somebody | `notify`, the alert rules (which stop with the module's grant), and the bell (whose stream ends when the authority that opened it does) |
| a second pair of eyes | the approval primitive and its policies |
| arithmetic a workspace writes | the formula engine (ADR 0020): decimal-exact, closed, named refusals |
| a spreadsheet of records | the import job: one job per file, each row through the owner's own action |
| a screen | the catalog: surfaces as TOML, components the client knows, checks it enforces |
| a rule another module's table must keep | the schema extension point, declared, applied in its own pass |

And what it may assume about the ground under all of that:

- **A workspace is a database, and the database keeps the boundary.** Not only
  the code: a request is answered as that workspace's own user, and another
  workspace reads and writes as nothing even inside one query stack (ADR 0023).
- **A rule the database can keep is kept by the database** (ADR 0014), and the
  eighteen idioms say how, with what each one costs.
- **Nothing reaches the data except through the door**, which is what makes an
  agent safe to give to a customer (ADR 0013).

## What this stops

- A module does not get a new platform mechanism because it would be convenient.
  It uses what is there, or the need becomes an ADR that says why the floor has
  to move and what moves with it.
- A module does not read another module's tables, and does not gain an
  exception (contract rule 10). What it needs, it asks for through an action,
  or the owning module publishes a lookup.
- The platform does not grow a tenth extension point in phase 3 without that
  ADR. Nine were enough for nine modules, and `docs/examples/module-hello`
  exercises all of them so that a tenth cannot be added quietly.

  The recompute section added on 2026-09-21 is this ninth point saying the rest
  of what it meant, not a tenth: the same file, the same fingerprint, the same
  call. A `DEFINE FIELD … VALUE` is computed on write, so redefining it moves
  nothing already stored and redefining the unique index over it indexes what is
  stored — the file is the truth only if it may also say what to do about the
  rows written under the rule it replaced.

  This was tested the day after it was written. The phase-2 audit found that a
  module's scheduled work is frozen at the first grant — `jobs::ensure` returned
  whatever row it found, so a job could never be corrected or retimed — and the
  obvious fix was a `jobs()` registration a module declares. That would have
  been the tenth point. What was done instead was to make the ninth honest:
  `jobs::ensure` reconciles the declaration the way `schema::apply` does. The
  rule works.

## What is deliberately still missing

Named here so that phase 3 does not rediscover them as surprises:

- **Erasure.** Deleting a person's data on request is one platform mechanism in
  phase 6, not a switch each module writes (decided 2026-09-18). *Built in
  phase 6: spec 030. A module declares `[[personal]]` and `[[keeps]]` in its
  manifest and writes no erasure code (`docs/module-contract.md`).*
- **Full-text search.** `products.list` scans; the index is a phase-3 debt with
  its own row in the rule list.
- **One server for many workspaces.** Today one server answers for one
  workspace; the design allows more and nothing has needed it. *Built in
  phase 3: ADR 0026.*
- **A screen for an import.** The catalog has no file input yet; scheduled for
  early phase 3, before the laboratory modules need it. *Built 2026-09-22:
  `input = "file"` and the import screens (spec 004, task 1).*

## The baseline

Phase 3 changes this platform. These are the numbers it must not quietly lose,
measured on the maintainer's machine against SurrealDB 3.2.4 and written into
phase 2's spec (003). The first four were measured on 2026-09-21 with `surrealkv`
on disk; the last one carries its own date and engine, and the difference
matters — a number measured on an engine nobody deploys is not a floor:

- choosing a workspace with fifty open: p50 0.069 ms, p95 0.118 ms;
- a page of 100 rows: p50 0.676 ms;
- one write through the door, chain and all, on disk: p50 8.0 ms;
- one workspace's schema checked by a release pass: about 25 ms each, and
  about 0.08 MB of the database's memory per workspace at rest — measured on
  workspaces no server had ever served, which the phase-2 audit pointed out is
  the one case "at rest" needed to cover: until that audit the scheduler
  appended about six thousand chain entries a day to a workspace where nobody
  worked. It no longer does, and the figure is worth taking again on a
  workspace a server has actually been serving;
- an availability check against a 200,000-line ledger: 2.7 s — **measured
  2026-09-18 with SurrealDB in memory, not re-measured on disk**, so treat it
  as the order of magnitude of a debt already named (ADR 0014, idiom 17) and
  phase 3's to pay, not as a number to compare a later run against. The phase-2
  audit re-measured only its dominant statement, the `math::sum` over 200,000
  rows: about 250 ms warm on either engine, about 570 ms on disk after a
  restart, so the engine moves this figure and the figure above does not say by
  how much.

## Consequences

- Phase 3's modules are written against a floor that is documented, measured
  and proved, and a change to it is visible as an ADR rather than as a commit.
- Anything the laboratory needs and does not find here is a decision, not a
  patch: the first samples module will find one or two, and each becomes an ADR
  before it becomes code.
- The audit at the end of each phase reads this list as the promise it is
  checking.
