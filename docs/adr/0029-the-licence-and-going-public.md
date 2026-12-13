# 0029 — The licence, and going public

The licence in this record is superseded: FSL-1.1-ALv2 with a CLA (ADR 0029,
amendment of 2026-12-13).

**Status:** accepted (2026-09-29),
with the licence and the contributor agreement to be read by a lawyer before the
repository is public; its private-code layout amended by spec 207 (2026-11-23)
and spec 207 amendment 1 (2026-11-24, last section)
**Date:** 2026-09-29
**Relates to:** 0003 (two editions), 0005 (the boundary rule, one repository),
0006 (when this repository goes public), AGENTS.md §7.

## Context

ADR 0005 put both editions in one repository and left two things for the moment
it goes public. The first was the licence, "chosen before it goes public, with
that fact in mind". The fact is that enterprise modules compile into the same
binary as the community core. The second was whether the enterprise folder stays
here under its own licence (as GitLab does) or moves to a private repository.
ADR 0006 set the moment: the end of the laboratory phase, which came on
2026-09-28.

The maintainer wants three things at once:

- the community edition free for anybody to use and to run on their own server;
- selected modules sold as a hosted subscription;
- enterprise depth for laboratories, and later for other sectors, that stays
  the company's.

## Decision

**The community edition is AGPL-3.0-only.**

- Anybody may use it, change it and run it, their own server included.
- Whoever offers a changed copy to others over a network must offer those
  changes too. A closed hosted fork is the one thing it rules out, and that is
  the business the hosted service lives on.
- `-only` rather than `-or-later`: a later licence the company has not read does
  not apply by itself.
- MIT and Apache-2.0 were weighed. They are GitLab's community choice and bring
  the most adoption, and they protect nothing. LGPL-3 was weighed too: it is
  written for libraries loaded at run time, which this binary does not do.

**Outside contributions come with a contributor licence agreement (CLA).** The
company holds the rights to the community code, so it may compile it with its
own enterprise modules into the binary the hosted service runs. A contribution
under the AGPL alone would take that away. Until the lawyer has written the
agreement, the repository takes no outside contributions; it is private anyway.

**Enterprise code lives in a private repository from the day this one is
public.** The separation stays the same one ADR 0005 made:

- enterprise crates are not members of the community build;
- they never edit a community file;
- an enterprise build checks them out at `src/enterprise/` beside this
  repository's code (superseded by spec 207: see the amendment at the end).

The folder holds only its README today, so the move costs nothing now and more
with every enterprise module written first.

**The order to public**, each step before the next:

1. The documented install is drilled on a clean machine
   (`.github/workflows/self-host-drill.yml`). Done on 2026-09-29, run
   36492245096 on GitHub's machines, in 69 minutes: the guide's install from
   nothing (the chain whole, 4 entries), and a laboratory upgraded in place
   from `d4656ae` that kept its customer, its sample's 3 tests and the 10 on
   its shelf, loaded three spreadsheets with no row refused, carried a sample
   to a 22,614-byte PDF report through three people, and came back from its
   backup under a new name with 3 people and a whole chain of 41 entries. The
   first run that day stopped at the report: the drill had the owner authorise
   themselves for a method, which the product refuses since the phase-3 audit.
2. A lawyer reads the licence, the CLA and the trade mark questions
   (questions 15–18, with the maintainer).
3. The history is scanned for secrets. Done on 2026-09-29: gitleaks 8.30.1 read
   321 commits, 16.9 MB, and found none. Every commit carries GitHub's noreply
   address, and the last private address in a file, in `Cargo.toml`, was taken
   out the same day.
4. `just release` makes 0.1.0.
5. The README says where Community's support is — GitHub Issues and
   Discussions, and e-mail (the company's decision of 2026-10-02) — and that the
   hosted service is the only place enterprise runs (ADR 0005, amended
   2026-10-02).
6. The maintainer makes the repository public. That is their act and nobody
   else's (AGENTS.md §7). On that day GitHub's private vulnerability reporting
   is switched on, which `SECURITY.md` points to.

**The previous system's code** is not published. Git ignores it.
It is where a phase reads the old behaviour it is
rebuilding: 523 features, 95 built, 216 placed in phases 4 to 7 and 199 in P8
onward, which that page still calls year two (the private legacy feature map).
Once every one of them is built, a parity audit compares the two systems feature
by feature. The old code is then archived in
the maintainer's private vault and deleted from this machine.

## Consequences

- `LICENSE` is the AGPL-3.0 text, and the workspace says `AGPL-3.0-only`.
- `CONTRIBUTING.md` says a contribution needs the CLA, and that none is taken
  before the agreement exists.
- A module written by an outside contributor can be sold in the hosted
  service's plans like any other, because the CLA grants the right.
- The enterprise build needs two checkouts: this repository, and the private
  one at `src/enterprise/`. The hosted service's image is built from that pair.
  (Superseded by spec 207: see the amendment below.)

## Amended by spec 207 (2026-11-23): what is public, what stays private

Spec 207 keeps the licence, the
contributor agreement and the order to public, and changes what the public
repository holds and where private code lives.

**Kept:** AGPL-3.0-only for the community core; the CLA; the six steps to
public; the previous system's code is not published.

**Superseded:**

- "Enterprise code lives in a private repository … an enterprise build checks
  them out at `src/enterprise/` beside this repository's code", and the
  consequence "the enterprise build needs two checkouts … built from that
  pair". There is no checkout composition. `xlarge-enterprise` becomes the
  commercial tier (cross-vertical paid modules plus hosting, support and
  compliance) and, like every vertical, depends on the core through git
  dependencies on an immutable community release tag, never a branch. The
  hosted image is built from one locked composition of core + tier + selected
  verticals, named by a compatibility manifest that records each tag, its
  resolved commit and the image digest.
- "enterprise depth for laboratories, and later for other sectors" as one
  private body of code. Each sector is its own repository: `xlarge-lims`
  first, private and hosted-only for now; `xlarge-port` and `xlarge-clinic`
  later. The target is to open the verticals under AGPL one by one when the
  owner decides (spec 207 decision 2); only `xlarge-enterprise` is meant to
  stay private.

**New, before going public:** the public `xlarge` carries no laboratory-only
code in its active tree, so the LIMS move (spec 207 rounds 1–2) comes before
step 6. Whether the published history may still contain the old laboratory
modules is decided before going public (spec 207, open flag "Public history").

**Done in the core (spec 207 step 2, 2026-11-25):** the active tree carries
none of the four laboratory modules or the laboratory vertical, and the README
says what the AGPL core does, that self-hosting it is free, that the company
hosts it for a small subscription, and that the commercial hosted offerings'
source is private and not included. The public-history flag is still open.

## Amended by spec 207 amendment 1 (2026-11-24): `xlarge-cloud` and the licences

Spec 207 amendment 1
(2026-11-24) changes the private side again: open code, paid
operation.

**Superseded:** "`xlarge-enterprise` becomes the commercial tier
(cross-vertical paid modules plus hosting, support and compliance)" above.
The private tier is `xlarge-cloud` (renamed from `xlarge-enterprise` on
2026-11-25), the same repository with its
history: the hosted operation only (control plane, metering and billing,
entitlements, contracted adapters, abuse rules), never opened. What two or
more verticals can use is the core's, under this AGPL: `esign`, `qms`,
`recall`, `procedures` and `stats` joined it in spec 207 steps 3.B and 3.C.
And "open the verticals under AGPL": a vertical the owner opens gets the
Business Source License 1.1 (A2), read by a lawyer first like this ADR's
licence.

**Walked (spec 207 step 5, 2026-11-25):** the core alone and every build
shape passed; only the hosted image's digest was left open.

## Amended by the core's Apache-2.0 licence (2026-12-07): the most contributors

Decided 2026-12-03: Apache 2.0 for the core, final; the lawyer approved the
change the same day. This replaces AGPL-3.0-only and the CLA of this ADR for
this repository only. The private repositories (laboratory, cloud, clinic,
port) stay private and are not touched.

**Changed:** the community core is Apache-2.0 (`LICENSE`, `NOTICE` and the
workspace metadata). Outside contributions need no CLA: each commit carries a
`git commit -s` sign-off certifying the Developer Certificate of Origin 1.1.
`NOTICE` records that SurrealDB is under the Business Source License 1.1 and may
not be used as a Database Service, and `TRADEMARKS.md` says what the names and
logos permit. `CONTRIBUTING.md` and the pull request template ask for the
sign-off.

**Why:** the owner wants the most contributors. Apache-2.0 is the licence the
widest set of people and companies can accept, and it keeps a patent grant;
MIT and Apache-2.0 were weighed in the original decision for exactly that
adoption. Closed products are built on top: a closed product may take the core
and add its own closed code, which the AGPL's network clause ruled out. What
the company sells is the hosted operation and the private verticals, not the
core code, so the core no longer needs the CLA's relicensing right. A
contribution under Apache-2.0 stays under Apache-2.0.

**Kept:** the six steps to public below, in their order; the lawyer's reading
before the repository is public; the private repositories and their licences;
the `xlarge-cloud` tier never opened; the verticals' Business Source License
1.1 when the owner opens one; the previous system's code is not published.

**Superseded in this ADR:** "The community edition is AGPL-3.0-only", the CLA
paragraph and the consequence lines that name them. They remain as the
decision record of 2026-09-29; this amendment is what holds from 2026-12-07.

## Amended by the untagged opening (2026-12-10): the source first, the signed release after

Step 4 of "The order to public" no longer comes before step 6. The repository
opens as source only: one fresh commit, without a tag. 0.1.0 follows on the key
day, when the release keys are made: it is tagged by hand and signed twice, with
Ed25519 and ML-DSA-87 (ADR 0044 decision 4). The other steps hold.

## Amended by FSL-1.1-ALv2 and a CLA (2026-12-13)

The core moves from Apache-2.0 with a DCO sign-off to the Functional Source
License 1.1, Apache 2.0 future licence (`FSL-1.1-ALv2`), with a contributor
licence agreement. Decided by the owner on 2026-12-13; the lawyer approved the
licence, the CLA and the trade mark questions the same day. The amendment of
2026-12-07 no longer holds for the licence and the sign-off; the opening of
2026-12-10 holds as written.

**Changed:** `LICENSE` is the FSL-1.1-ALv2 text, the licensor Yerly İleri
Teknoloji Limited Şirketi; the Apache License 2.0 text, the future licence, is
in `LICENSES/Apache-2.0.txt`. The workspace and its fixtures say
`FSL-1.1-ALv2`, and `deny.toml` allows it for our own crates only.
Contributions are accepted under the Yerly XL CLA 1.0 (`CLA.md`,
`CLA-corporate.md`): a contributor outside Türkiye accepts it by a comment on
the first pull request; one living in Türkiye signs it as a PDF, by qualified
e-signature or by hand, because Turkish copyright law asks for written form
(FSEK art. 52). A maintainer records each acceptance in
`.github/cla-signers.txt`; no third-party CLA service is used. The product's
name is Yerly XL; `xlarge` is the program's name (`TRADEMARKS.md`).

**Why:** a larger company must not be able to sell the current core as a
competing product or hosted service; hosting for others becomes a commercial
licence and the partner programme's door. Customers still run it free for
their own company, and service providers may install and adapt it for them.
Two years is enough: Turkish e-invoice, VAT and payroll rules change every
year, so a two-year-old release is not a competing product. The CLA keeps the
licence changeable (to MPL-2.0 or Apache-2.0 later) and carries a promise, its
section 4, that released contributions never become less available.

**Rejected:** Apache-2.0 (no protection, and irreversible once released),
MPL-2.0 (no protection against hosting), LGPL-3.0 (a re-linking burden for
Rust binaries), AGPL-3.0 (partners' closed modules unclear, and SurrealDB
would need an exception), BSL 1.1 (a hand-written grant every reader must
review, and up to four years).

**Kept:** the order to public, the private repositories and their licences,
`NOTICE` and its SurrealDB terms, and the KVKK notice for contributors.
