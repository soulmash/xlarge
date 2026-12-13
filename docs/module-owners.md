# Who owns what

Every module has one owner. The owner is not the only person who may change it;
they are the person who answers for it.

An owner:

- reviews every change to their module against `docs/review-checklist.md`, and
  is the one who says whether a change is in;
- keeps the module's `README.md`, its `module.toml` rule rows and its i18n files
  true — a rule row that no longer matches the code is the owner's bug, not the
  next reader's puzzle;
- answers what its actions mean when another module or the platform asks,
  because a module never reads another module's tables (contract rule 10);
- is told first when a phase-end audit or an independent review finds something
  in it.

Until a contributor takes one, every module is the maintainer's. The table
below exists so that the day a contributor takes one, there is a place to write
it down and one sentence about what they took on.

| Module | Edition | Owner | Owns |
|---|---|---|---|
| `platform` | community | @yerlytech | tenancy, identity, permissions, the chain, files, jobs, alerts, approvals, formulas, imports |
| `uom` | community | @yerlytech | units of measure and conversion between them |
| `departments` | community | @yerlytech | the departments a workspace is divided into |
| `partners` | community | @yerlytech | customers and suppliers |
| `products` | community | @yerlytech | products, their unit and their conversion |
| `employees` | community | @yerlytech | people who work here, and their positions |
| `stock` | community | @yerlytech | places, batches, the move ledger, availability |
| `equipment` | community | @yerlytech | the asset tree and maintenance |
| `calibration` | community | @yerlytech | readings in force, and the lock that stops work on an instrument past its date |
| `catalog` | community | @yerlytech | the surfaces a client draws, and what may be declared on them |
| web client | community | @yerlytech | the shell, the renderer and the browser tests |

`.github/CODEOWNERS` says the same thing in the form GitHub reads, so a pull
request asks the right person without anybody remembering to.

## Taking one over

A contributor takes a module when they have already sent two changes to it that
went in, and they say they want it. The maintainer writes their name in the
table and in `CODEOWNERS`, in one commit, and that is the whole ceremony. What
they take on is the list at the top of this page.

Giving one back is the same thing in reverse, and needs no reason.

## The edition line

A module marked `enterprise` does not compile into the community build
(ADR 0005). Its owner keeps that true: a community module may not depend on an
enterprise one, and `just test` on a community checkout is what proves it.
