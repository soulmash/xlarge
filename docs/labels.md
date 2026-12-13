# Labels

The labels the public repository starts with (spec 209), and the first
"good first issue" candidates. The issue templates in `.github/ISSUE_TEMPLATE/`
put `bug`, `enhancement`, `question` and `needs-triage` on a new issue; the
rest are put on by whoever triages it.

## The labels

GitHub creates the first nine in a new repository; they are kept as they are,
so nothing has to be renamed on the day. The last six are this project's.

| Label | Colour | Means |
|---|---|---|
| `bug` | `d73a4a` | Something does not do what it should. |
| `enhancement` | `a2eeef` | Something it should do and does not yet. |
| `question` | `d876e3` | A question, not yet a bug or a feature. |
| `documentation` | `0075ca` | A page under `docs/`, a README or a help article. |
| `good first issue` | `7057ff` | Small, inside one folder, with a model to copy. The list below. |
| `help wanted` | `008672` | Wanted, and nobody here is on it. |
| `duplicate` | `cfd3d7` | Already open elsewhere; the comment links it. |
| `invalid` | `e4e669` | Not something this repository can act on. |
| `wontfix` | `ffffff` | Decided against; the comment says why. |
| `needs-triage` | `fbca04` | Nobody has read it yet. Taken off when it has a type and an area. |
| `translation` | `c5def5` | A dictionary (`i18n/*.toml`) or a help article in another language. |
| `area: platform` | `1d76db` | `src/platform/`: tenancy, identity, permissions, audit, files, jobs. |
| `area: modules` | `1d76db` | A module under `src/modules/`; the issue names which. |
| `area: web` | `1d76db` | The web client, `src/apps/web/`, and its walks. |
| `area: self-host` | `1d76db` | `deploy/`, `docs/self-host.md` and the `xlarge` installer (`src/apps/harbor/`). |

On the day the maintainer makes the project's six with
`gh label create "<name>" --color <colour> --description "<means>"`, once each.

## Good first issue candidates

Each is one issue on the day, labelled `good first issue` and its area. Each
stays inside one module's folder or one new file, and names a file already
in the tree to copy the shape from. `just contributor-check` is green before
and after.

### A walk of its own (`area: web`)

A module's screens walked at a phone's width and a laptop's, the way
`src/apps/web/tests/okr.spec.ts` walks objectives.

1. **Controlled procedures have no walk.** Write
   `src/apps/web/tests/procedures.spec.ts` over the screens in
   [`src/modules/procedures/surfaces/`](../src/modules/procedures/surfaces/):
   a procedure, then one execution of it.
2. **Statistics have no walk.** Write `src/apps/web/tests/stats.spec.ts` over
   [`src/modules/stats/surfaces/`](../src/modules/stats/surfaces/): one
   capability study and one measurement-system study.
3. **The signature walk, over the core's own document.** The esign walk stayed
   behind because it signed a laboratory sample; the core now signs the
   quality report. Walk the list, one signature and the verification page over
   it. What is missing and why: [`docs/core-requests.md`](core-requests.md),
   "esign: the signature walk"; the signature it can use is made in
   [`src/apps/web/tests/qms-report.spec.ts`](../src/apps/web/tests/qms-report.spec.ts).

### A test that tries to break a rule (`area: modules`)

4. **Procedures have no rule tests.** Its schema refuses things in some thirty
   places ([`src/modules/procedures/schema.surql`](../src/modules/procedures/schema.surql)),
   and [`src/modules/procedures/tests/`](../src/modules/procedures/tests/) has
   only `it.rs`. Add `tests/rules.rs` with one test per refusal, each doing the
   forbidden thing, the way
   [`src/modules/visitors/tests/rules.rs`](../src/modules/visitors/tests/rules.rs) does.

### A second help article (`documentation`, `area: modules`)

These modules carry one help article; YerlyBot answers from them. Each new
article is three files (`<topic>.en.md`, `.tr.md`, `.de.md`) in the module's
`help/` folder and three more lines in its `HELP` list in `src/lib.rs`.
`just test` refuses an article missing in one language, so a contributor who
does not write Turkish or German writes the English one and asks for the
other two in the pull request before it can merge. Copy the shape of
[`src/modules/stock/help/count.en.md`](../src/modules/stock/help/count.en.md).

5. **Units: converting.** [`src/modules/uom/help/`](../src/modules/uom/help/)
   says how to add a unit; a second article says how a quantity is converted
   and why litres do not become kilograms.
6. **Visitors: the day at reception.**
   [`src/modules/visitors/help/`](../src/modules/visitors/help/).
7. **Teams: who is in which team.**
   [`src/modules/teams/help/`](../src/modules/teams/help/).
8. **Objectives: closing a quarter.**
   [`src/modules/okr/help/`](../src/modules/okr/help/).
9. **Lunch: the day's orders.**
   [`src/modules/lunch/help/`](../src/modules/lunch/help/).
10. **Emergencies: logging a drill.**
    [`src/modules/emergency/help/`](../src/modules/emergency/help/).
11. **Departments: moving a person.**
    [`src/modules/departments/help/`](../src/modules/departments/help/).
12. **Statistics: reading a capability study.**
    [`src/modules/stats/help/`](../src/modules/stats/help/).

### A word in another language (`translation`)

13. **Read a module's German dictionary against its English one.** Pick a
    module, read `i18n/de.toml` beside `i18n/en.toml`, and fix a word that
    reads like a translation rather than German. One module per pull request;
    [`src/modules/visitors/i18n/`](../src/modules/visitors/i18n/) is a small
    one to start with. Only the words change: `just test` refuses a word
    that is in one language and not the others.
