# 0005 — Editions and the boundary rule

The licence in this record is superseded: FSL-1.1-ALv2 with a CLA (ADR 0029,
amendment of 2026-12-13).

**Status:** accepted; its repository layout amended by spec 207 (2026-11-23) and spec 207 amendment 1 (2026-11-24), the last two sections
**Date:** 2026-09-14

## Context

ADR 0003 decided that one product ships as two editions, community and enterprise,
and that the enterprise edition holds the ISO 17025 laboratory depth. It did not say
what technically separates the editions, or how to decide which side a new capability
falls on. Research went back and forth between "sector packs are enterprise" and
"basic lab work is free, compliance is paid".

Two facts shaped the decision. The previous system had no paying customers yet, so the
community edition has to be worth adopting on its own. And the laboratory domain is
the maintainer's strength, so hiding all of it behind a paywall would leave the public
edition indistinguishable from any other ERP.

One recurring question is settled here as well: Yerly XL is a full ERP, not an add-on
to another ERP.

## Decision

**One repository, two build profiles.** This repository holds both editions, the way
GitLab does. Community code lives in `src/platform`, `src/modules`, `src/catalog`,
`src/verticals` and `src/apps`. Enterprise code lives only under `src/enterprise/`
(its own modules and vertical presets) and never modifies a community file. The
community build does not compile the enterprise crates at all: the exclusion is
decided at build time by crate membership, not by a runtime flag, so a community
binary physically contains no enterprise code. The enterprise build is the same
workspace with those crates included, and it is what the hosted service runs.

The repository stays private until the community edition is ready to publish. At
that point the enterprise folder is either kept here under its own license or split
into a private repository; the folder discipline makes both mechanical. (Revised the
same day from "two repositories": for one maintainer working with agents, a second
repository is daily friction, and the hosted service runs one binary anyway.)
*Decided on 2026-09-29 (ADR 0029): the enterprise crates move to a private
repository on the day this one is public, and an enterprise build checks them out
at `src/enterprise/`. The community licence is AGPL-3.0-only, with a contributor
agreement.* *Superseded on 2026-11-23 by spec 207 (the last section): no
checkout; the core, the `xlarge-enterprise` tier and each vertical are their
own repositories, the tier and the verticals pinned to one immutable core
tag, and a compatibility manifest names every hosted build.*

**Self-hosting is free.** Anyone may run the community edition on their own server.

**The client applications are shared.** One web app and one mobile app connect to a
community server or an enterprise server alike. Clients therefore contain no
sector-specific code. Sector knowledge lives on the server and reaches the client as
data, through server-driven UI.

**The boundary rule: daily work is free; regulation and accreditation are paid.**
A capability that an auditor or an accreditation body requires belongs to enterprise.
A capability that the person at the bench or the desk needs to get the day's work done
belongs to community. Every new module answers this question in its manifest.

Applied to the laboratory vertical:

| Community (daily work) | Enterprise (what the auditor asks for) |
|---|---|
| Sample intake, states, labels and QR | Accreditation scope and mark rules |
| Analysis requests, worklist | Certificates of analysis: revisions, decision rules, QR verification |
| Methods, parameters, versioned specifications | Part 11 electronic signatures, audit hash chain [^chain] |
| Result entry, three-stage approval, formula engine | Blind analysis, QC (Westgard, Levey-Jennings, proficiency testing) |
| Equipment and calibration lock, reagent expiry | Measurement uncertainty, method validation, MSA |
| Basic test report PDF, read-only customer portal | ELN, environment logs, reference-standard traceability, management review depth |

**A vertical is an enterprise product** (laboratory, dental, and so on): a set of
modules, presets, seeds and templates on top of the community base. Its daily-work
base lives in community.

## Consequences

- The community edition must be genuinely useful to a laboratory on its own. That is
  the adoption funnel: try it self-hosted, pay when accreditation requires the depth
  (since 2026-10-02 the paying is done in the company's hosted service, the only
  place enterprise runs: see the amendment below).
- Extension points are a first-class platform feature, because enterprise only adds:
  schema fields on community tables, new actions and hooks on existing ones, domain
  events, named slots in community screens, navigation entries, seeds, translations,
  permissions. A change a vertical needs inside a community module is made here, in
  public, and benefits everyone.
- In a hosted setup where one binary serves both editions, a per-tenant entitlement
  table decides what a tenant may use. The community binary simply contains no
  enterprise modules.
- Enterprise modules compile into the same binary as the community core. The license
  of this repository is chosen before it goes public, with that fact in mind.
- Not decided here: the folder layout and the anatomy of a module. Both are tested
  against a real module in phase 0 before they get an ADR.

[^chain]: **Overtaken by ADR 0011 (2026-09-15).** The hash-linked chain is
community platform, built in phase 1 and shipped in the free edition: an audit
trail only a paying customer can have is not an audit trail, and every workspace
needs one to be trustworthy at all. What stays enterprise is what regulation
adds on top — Part 11 signature meaning, re-authentication and the verification
report — which is ADR 0011's own wording. This row is left as written because it
is the record of what was decided in September; the correction is here.

## Amended 2026-10-01: the e-document

The company's pricing plan asked which side the e-document is
on. The rule answers it. **Issuing an invoice is daily work: community** —
numbered, frozen, printed, written out as a UBL file the laboratory can hand to
anybody. **Sending it to the tax office through an integrator (e-Fatura,
e-Arşiv, e-İrsaliye) is what the law requires: enterprise**, sold as a prepaid
bundle of documents. A community workspace keeps its UBL files and sends them
with any integrator it likes, by hand; the integrator connection is the paid
part.

## Amended 2026-10-02: enterprise runs only in the hosted service

The company decided that **enterprise runs only
on the company's own servers**, as the hosted service. There is no installed
enterprise, no licence file and no "purchase plus maintenance"; enterprise
code is never handed to anybody. The rule above is unchanged — daily work is
free, regulation and accreditation are paid — and what changes is where paying
happens: a laboratory that runs Community on its own server and needs the
auditor's depth moves to the hosted service (a takeout and a restore,
ADR 0026). The per-workspace entitlement table is how the hosted service
decides what each workspace may use, and it stays. The client applications
stay shared and carry no enterprise screen.

## Amended 2026-10-12: the owner switches community modules

Spec 081 lets a workspace's owner switch its community modules on and off from
a screen ([ADR 0037](0037-the-owner-switches-the-modules.md)). The entitlement
table stays in the platform's database and stays the hosted service's answer
about enterprise: only the operator grants an enterprise module. Community
means the code is the workspace's, so which of it is on is too.

## Amended by spec 207 (2026-11-23): repositories, not build profiles

Spec 207 keeps this ADR's rule
and changes where the code lives.

**Kept:** the boundary rule (daily work is free, regulation and accreditation
are paid) as the test for the commercial tier; the extension-only boundary
(sector and tier code only adds through schema extensions, actions, hooks,
events, slots, navigation, seeds, translations and permissions, and never
edits a core file); shared clients with no sector code; free self-hosting of
the core; the 2026-10-02 amendment (paid code runs only in the hosted service,
spec 184's self-hosted e-document add-on being the one exception).

**Superseded:**

- "One repository, two build profiles" and the 2026-09-29 note that an
  enterprise build checks private crates out at `src/enterprise/`. Each
  vertical and the tier is its own Cargo workspace that depends on
  `xlarge-platform`, `xlarge-door`, the community server library and the
  community module crates it needs as **git dependencies on an immutable
  release tag**. A branch, `main`, `latest`, a path to a sibling checkout or a
  copied tree is refused. `Cargo.lock` records the resolved commits; a
  compatibility manifest records the core, tier and vertical tags and commits
  of every hosted build.
- "Community code lives in … `src/verticals`" and the laboratory table's left
  column. The laboratory's daily work (`lab_methods`, `lab_samples`,
  `lab_results`, `lab_reports`) and its preset and seeds leave the community
  core for the private `xlarge-lims`, which ends free self-hosted laboratory
  work (spec 207 decision 1). General modules a laboratory uses (`equipment`,
  `calibration`, `quality`, `documents`, `customer_portal`, and the rest) stay
  community. The right column's ISO/inspection depth goes to `xlarge-lims`;
  the cross-vertical paid modules go to `xlarge-enterprise`.
- "A vertical is an enterprise product … Its daily-work base lives in
  community." A vertical is now its own repository, private and hosted-only
  for now, to be opened under AGPL later (decision 2). Its general base lives
  in community; its sector-only daily work lives with the vertical.
- "The community edition must be genuinely useful to a laboratory on its own."
  It must be genuinely useful as a general ERP; laboratory work is the
  vertical's.

**New:** a needed core change is made and released in community first,
followed by a pin bump; a vertical never patches core. The boundary is held by
`src/platform/tests/edition_boundary.rs`. Its allow-list of the day's
crossings (from the boundary map, spec 219) could only shrink, and
emptied when the laboratory's crates left the core (spec 207 step 2.5): a
sector crate named anywhere in the core now fails.

**Done in the core (spec 207 step 2, 2026-11-25):** the four laboratory
modules, the laboratory vertical, its walks, demo, words, bundles and web
specs have left this repository; `docs/apps.md` names `xlarge-lims` once
instead of listing its apps.

**Done in the core (spec 207 step 3.0, 2026-11-25):** the checkout recipes
(`just enterprise`, `just sweep-enterprise`) are gone; this tree builds the
core alone, and `just clean-core` builds and tests a clean clone of it with
the lockfile. The tier and the verticals build in their own repositories from
a compatibility manifest, whose format and check are in
[`docs/editions.md`](../editions.md).

## Amended by spec 207 amendment 1 (2026-11-24): open code, paid operation

Spec 207 amendment 1
(2026-11-24) changes the test for what is paid.

**Superseded:** "the cross-vertical paid modules go to `xlarge-enterprise`"
above. The company's rule becomes open code, paid operation, and the rule for
a module shared across sectors is: **what two or more verticals can use belongs to the
core**, under the AGPL; a vertical keeps only its own glue. `esign`, `qms`,
`recall`, `procedures` and `stats` joined the core (spec 207 steps 3.B and
3.C), `filing` follows when it is built. The private tier is `xlarge-cloud`
(renamed from `xlarge-enterprise` on 2026-11-25): the hosted operation only, which a customer cannot rebuild (control
plane, metering and billing, entitlements, the contracted adapters such as
`einvoice`, abuse rules). Spec 184's self-hosted e-document add-on stays the
one self-hosted paid exception, as a contracted adapter there. Verticals stay
private and hosted-only until the owner opens one, then under the Business
Source License 1.1 (A2).

**Kept:** the extension-only boundary, shared clients with no sector code,
free self-hosting of the core.

**Walked (spec 207 step 5, 2026-11-25):**
the acceptance walk passed for every build shape; the pinned
module map (`src/platform/tests/fixtures/module-map.toml`) gives every module
of spec 207's map, as amended, one destination.
