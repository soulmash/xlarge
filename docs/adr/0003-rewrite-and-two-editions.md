# 0003 — A rewrite, and two editions

The licence in this record is superseded: FSL-1.1-ALv2 with a CLA (ADR 0029,
amendment of 2026-12-13).

**Status:** accepted; what "two editions" means amended by spec 207 (2026-11-23, last section)
**Date:** 2026-09-12

## Context

Yerly XL already exists and runs in production. It is a multi-tenant ERP with a
laboratory (LIMS) depth, built on Rust, Axum, sqlx and PostgreSQL, with a SolidJS
panel and a SwiftUI app.

It is also tangled. Counted in the existing codebase:

| Layer | Files | Layout |
|---|---|---|
| Module catalog | 46 entries | a static list compiled into the binary |
| HTTP route files | 144 | one flat directory |
| Data access files | 139 | one flat directory |
| Migrations | 170 | one ordered directory |
| Web screens | 177 | one flat directory |

The catalog holds one key named `lims`. Behind that single key sit analysis runs,
calibration, certificates of analysis, electronic lab notebooks, design of
experiments, accreditation scope, CAPA, complaints, chain of custody, electronic
signatures, blind analysis and measurement system analysis.

So a module is not a thing you can pick up. Its pieces live in five flat
directories and a static list. Extracting one means finding six unrelated files by
naming convention and hoping you found them all.

## Decision

**This repository is a rewrite, not a migration.** The existing implementation is
kept read-only and is not published. It is read for its domain
knowledge, its schema and its hard-won edge cases. It is not copied in.

**Two editions are produced from one codebase.**

- **Community** — every general module and every industry vertical. Open source.
- **Enterprise** — the ISO 17025 laboratory depth. Closed.

**This repository holds one product.** The consumer app and the games live in
their own repositories on the same backbone. No monorepo.

## What is deliberately not decided yet

Recording these so nobody mistakes silence for agreement.

- **The database.** Moving from PostgreSQL to SurrealDB is under consideration.
  The existing system carries 170 migrations and row-level security on PostgreSQL 17.
  Research through August and September went back and forth across nine documents
  and never landed. This will be decided while porting the first module, against
  real code, not in the abstract.
- **Module granularity.** Whether a module is a directory inside a few crates or a
  crate of its own. Migrations are globally ordered in the database, and dozens of
  crates cost compile time.
- **Where the community and enterprise boundary falls.** A proposal exists. It has
  not been agreed.
- **The frontend.** Whether SolidJS carries forward, and where server-driven UI fits.

## Consequences

- Nothing is ported wholesale. Every module is read, understood and rewritten.
  That is slower per module and leaves no tangle behind.
- The old system keeps running untouched while this one is built.
- Open sourcing is a day-one constraint, not an afterthought. Code, comments,
  commit messages and `docs/` are English. Private notes stay with the
  maintainer and are never committed.
- The proposed module architecture stays a proposal, with the maintainer,
  until it has been tested against a real module.

## Amended by spec 207 (2026-11-23): one core, sector repositories, one paid tier

Spec 207 changes what "two
editions" means. The rewrite decision, the read-only old system and the
English-only rule are unchanged.

**Superseded:** the two edition bullets above. "Community — every general
module and every industry vertical" and "Enterprise — the ISO 17025 laboratory
depth" no longer describe the target layout. In their place:

- **Community core** (`xlarge`, this repository): general modules, the shared
  clients and the platform, public under AGPL-3.0-only (ADR 0029). It carries
  no laboratory-only code in its active tree.
- **Sector verticals**, each its own repository pinned to a community release:
  `xlarge-lims` for laboratories now, `xlarge-port` and `xlarge-clinic` later.
  For now they are private and hosted-only (spec 207 decision 1); the target is
  to open each one under AGPL when the owner says its time has come (decision
  2). The four laboratory daily-work modules (`lab_methods`, `lab_samples`,
  `lab_results`, `lab_reports`) and the nine ISO/inspection modules move to
  `xlarge-lims`.
- **`xlarge-enterprise`**: the commercial tier — cross-vertical paid modules
  (`einvoice`, `esign`, `qms`, `procedures`, `recall`, `stats`, `filing`) plus
  hosting, support and compliance. Not a collection of verticals.

**Kept:** "This repository holds one product… No monorepo." A vertical or the
tier consumes the core as git dependencies on one immutable release tag, never
a branch and never a copied checkout. A compatibility manifest records the
core, tier and vertical tags, their resolved commits and the hosted image's
digest. The tangle this ADR rejected is the reason one enterprise repository
must not grow every vertical.

**Done in the core (spec 207 step 2, 2026-11-25):** the laboratory's modules
and vertical have left this repository for `xlarge-lims`.

**Done in the core (spec 207 step 3.B, 2026-11-25):** amendment 1 sends the
tier's shared modules to the core. `esign`, `procedures` and `stats` are
community modules here; `qms` and `recall` follow in their own steps.

**Done in the core (spec 207 step 3.C, 2026-11-25):** `qms` and `recall` are
community modules here too, so all five shared modules are the core's; of the
old tier list only `einvoice` (to `xlarge-cloud`) and `filing` (not built)
remain outside it.

**Amended by spec 207 amendment 1 (2026-11-24):** the bullet
"`xlarge-enterprise`: the commercial tier" above is superseded. The private
tier is `xlarge-cloud` (renamed from `xlarge-enterprise` on
2026-11-25): the hosted operation only (control plane,
metering and billing, entitlements, contracted adapters such as `einvoice`,
abuse rules), never opened. What two or more verticals can use is the core's.
A vertical the owner opens gets the Business Source License 1.1, not the
AGPL. The acceptance walk (step 5)
was finished on 2026-11-25.
