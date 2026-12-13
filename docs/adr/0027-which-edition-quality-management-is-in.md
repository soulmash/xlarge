# 0027 — Which edition quality management is in

**Status:** accepted (2026-09-24);
**amended** by spec 207 amendment 1 (2026-11-24): `qms` joins the
core, landed in spec 207 step 3.C. See "Amendment: qms joins the core" below.
**Date:** 2026-09-24
**Relates to:** 0005 (daily work is free, regulation and accreditation are
paid), 0006 (year-one scope), the roadmap's year-two backlog and "nothing the
previous system did is dropped" (2026-09-24), spec 004 §5.

## Context

The previous system's `qms` module was on by default and solid: 37 routes and
18 tables (the private legacy module-catalog notes §11), and every laboratory had it,
because the laboratory's out-of-specification flow wrote into it
(`lims ⇒ qms`, §3). What it held, from `docs/invariants.md`'s `qms` rows:

- quality check points and the checks recorded against them, each check
  keeping a copy of the tolerance it was judged by;
- nonconformities and incidents, each numbered per year, moving through their
  states one guarded step at a time;
- corrective and preventive actions (CAPA) with their own actions, and the
  bridges that open one from a nonconformity, an incident, a complaint or an
  audit finding, each at most once;
- customer complaints with their state sequence, and customer satisfaction;
- internal audits and their findings;
- management reviews, locked once finalised;
- a risk register ordered by likelihood × severity, and quality objectives;
- checklists (templates and filled-in instances);
- an annual quality report and a crisis dashboard, both computed on reading.

The roadmap left QMS in the year-two backlog, "in the edition the P3 ADR
chose". A laboratory moving from the previous system would therefore lose it
for a year, which the rule of 2026-09-24 does not allow.

## Decision

**Split it by the rule ADR 0005 already applies**: what a business does every
day is community; what an accreditation or a certification asks it to run as a
management system is enterprise.

**Community — `quality` (daily work):**

- quality check points and checks, with the tolerance copied onto the check;
- nonconformities and incidents, numbered and moving through their states;
- customer complaints, their states and the answer given;
- checklists.

A laboratory's result out of specification opens a nonconformity through the
outbox event it already writes (`lab_results.out_of_spec`), with no knowledge of
either edition in the laboratory's modules.

**Enterprise — `qms` in `src/enterprise/` (the management system; since spec
207, the commercial tier's repository `xlarge-enterprise`):**

- CAPA with its actions, effectiveness check and closure, and the bridges that
  open one from a nonconformity, an incident, a complaint or an audit finding —
  added to the community records through the extension points (a hook and a
  slot), never by editing them;
- internal audits and findings; management reviews; the risk register; quality
  objectives; customer satisfaction and its trend; the annual quality report.

**When:** the community part in P4 beside the commercial modules, where the
roadmap already had quality checks on goods received, with documents the first
thing to slip if P4 runs long; the enterprise part in P5 beside accredited
reporting, because both answer ISO/IEC 17025 clause 8 and a laboratory seeking
accreditation needs them together. P5 goes from six weeks to eight, the most a
phase may take, with blind analysis and then the risk register, objectives,
satisfaction and annual report as its cut line; on paper the year grows by two
weeks, to 52 planned and 2 of buffer.

## What this does not do

- It does not decide prices or how an enterprise licence is sold.
- It does not decide document control; `documents` stays in P4 as planned.
- It does not move anything of the laboratory's daily work out of community.

## Amendment: qms joins the core (2026-11-25)

Spec 207 amendment 1 (2026-11-24) replaces the split's edition
line by one rule: **what two or more verticals can use belongs to the core**.
A management system around daily quality is one: a factory, a clinic and a
port are certified against ISO 9001 as a laboratory is accredited against
ISO/IEC 17025. So `qms` is a community module in `src/modules/qms` (spec 207
step 3.C), and the "Enterprise — `qms`" heading above no longer holds.

**`quality` and `qms` stay two modules.** `quality` keeps the daily records
(check points and checks, nonconformities, incidents, complaints,
checklists); `qms` manages the system around them (CAPA, internal audits,
management reviews, the risk register, objectives, satisfaction and the
signed annual report). Their tests say so: each crate's own suite stands
alone, a workspace may have `quality` without `qms`, and `qms` reaches
`quality` only through a hook, three fills and quality's published door,
never its tables (contract rule 10).

What changed on the way in: the core subscribes to no vertical's event, so a
result out of specification is followed by one CAPA through the vertical's
own glue (`qms::bridges::follow_result`); whose report a customer rates is the
lookup `qms.owner_of_report`, which a vertical answers; and the audit
question bank is sown with ISO 9001's clause headings, a vertical adding its
own standard's (17025's for the laboratory, in `xlarge-lims`).
