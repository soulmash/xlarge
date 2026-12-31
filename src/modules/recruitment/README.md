# recruitment

Job openings and their applicants (spec 119): openings numbered
ILN-2026-0001 with how many are sought; applicants moved through the
company's stages one at a time, rejected with a reason or hired once into
a staff card; the opening closed by hand or once filled; and an applicant
kept so many days once their opening closed, then erased by the nightly
sweep.

| | |
|---|---|
| Edition | community |
| Group | organisation |
| Depends on | employees, departments |
| Schema version | 11 |

## The rules the database keeps

- Every recruitment row belongs to one legal company (spec 199). An opening
  takes its creator's current company and number series; an applicant follows
  the opening, including a public application or incoming mail. Moves,
  interviews, ratings, surveys, answers, replies, skills and tags follow that
  applicant or opening. Stages, settings and the source, tag and degree
  catalogues are per company. Existing rows migrate to `company:the`. A
  non-first company's mail alias carries its company prefix so equal opening
  numbers still have distinct addresses.
- An opening is open or closed, closed with its day; never more hired than
  sought; never deleted.
- An applicant names one opening and a stage of that company's; a staff
  card, once written on them, is never taken off or replaced; never deleted.
- A move is kept as it was made: from where, to where, by whom and when.
- Every write names the version it read.

## The rules the code keeps

- The stages are the company's: applied, screening, interview and offer
  sown open, then hired and rejected; the owner's managers rename them,
  reorder them, add open ones and put them away. An applicant starts in the
  first open stage and moves to the next, from the stage read; rejected
  with a reason from any open stage; hired only from the last.
- A hire marks the applicant hiring and takes a seat of the opening in one
  transaction, at the version read, before the staff card is made through
  employees' door (`just rehearse hires`: eight hires of one applicant, and
  eight applicants for a seat of one, at once over two servers, leave one
  card each time, three rounds); then the card is linked, the move kept and
  the opening closed once filled. A card refused puts both back. A link
  that fails after the card exists keeps that card on the applicant and the
  seat taken, and the next hire finishes without a second card.
- Anybody may see the openings; the applicants are shown to those who
  recruit (`recruitment.write`). Closing, hiring and the stages are
  `recruitment.admin`'s; how long an applicant is kept is the owner's alone.
- An applicant is personal data (`[[personal]]`): erased by request through
  the platform's erasure, and by the nightly `recruitment.sweep` once
  rejected, or once their opening closed, more than the keeping period ago
  (30 days, or fewer if the owner says so; decided
  2026-10-14). Erasure clears the name, contact details, notes, reason,
  survey response, reply bodies, skill and interview notes, the address and
  words of their mails in the outbox, and every ordinary attachment about the
  applicant. The old survey link is retired. Applicant, survey and reply rows
  stay without personal content for anonymous pipeline counts. Only an
  applicant whose own consent to the pool is recorded (the day
  and how) is kept longer, until they withdraw it and the keeping period after.
  A repeated sweep does nothing. A takeout restored from before a requested
  erasure has that erasure reapplied; one restored before a scheduled erasure
  is erased again by the next night's sweep. Every sweep stays inside its
  company, and the nightly one reads each company's own days.

An opening names the employees who interview for it. An interview is a
start and an end; the calendar shows it on the day it starts where the
workspace is. Each interviewer rates that interview once, from 1 to 5.
An applicant's source, tags and degree come from catalogues. The expected
and offered salary are whole minor currency units. The talent pool lists refused
applicants who consented to be kept; the sweep still erases a refused
applicant who did not. An opening's survey may name the stage that sends
it: entering that stage mails the applicant a link, and the score is shown
on their card beside the stage's name.

## Screens

Job openings (by state, searched, one written), one opening (its applicants,
one added with a CV; Close), one applicant (To the next stage, Hire,
Reject; what happened) and the recruitment stages with how long applicants
are kept.

## Tested

`tests/company.rs` (two companies' applicants, salaries, surveys, replies,
company-scoped erasure and raw record-session writes; parent-company public
applications; the `company:the` migration), `tests/rules.rs` (an opening for
two filled by two hires, the stage read, rejection, hired once, repeat-safe
sweeps with replies, survey responses and attachments, the stages' own order,
two workspaces), `src/apps/server/src/erasure_walks.rs` (requested erasure and
takeout reapplication), `just rehearse hires` and
`src/apps/web/tests/recruitment.spec.ts` (at a phone's width and a laptop's).
