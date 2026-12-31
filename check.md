# Check of modules 6

Checked at main `00978fc8` (reports written at `ded65fa73cc3`). 33 findings: 33 STILL WRONG, 0 FIXED ON MAIN, 0 INTENDED, 0 UNCLEAR. None is judged elsewhere. 39 tests were run now (32 from the report, 7 new) and all 39 fail, each at the assertion it was written for. Many helpers were not quoted in the report and were written again. Four findings (5, 9, 15, 16) were only read. The verdicts did not move, but the reach of many findings is smaller than the report's text suggests: 2, 3, 13, 14, 20, 27, 28 and parts of 4, 26, 29 and 32 need an action that no screen offers.

Main moved to 3b42bcb6 (#465, payments on iyzico's page) while this was written. It touches modules of this list: the tests of trainings were run again there, with the same results.

| Finding | Verdict | Test run now | Weight | Place |
|---|---|---|---|---|
| 6.4 A refused grid or combo leaves part of its lines | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/sales/src/matrix.rs:68`, `src/modules/sales/src/combos.rs:116` |
| 6.2 An order from a quote loses the loyalty discount | STILL WRONG | fails | money, stock or books wrong | `src/modules/sales/src/orders/write.rs:123` |
| 6.3 A revision drops the loyalty discount and the extra pages | STILL WRONG | fails | money, stock or books wrong | `src/modules/sales/src/actions/decisions.rs:423` |
| 6.14 Accrued revenue ignores the loyalty discount | STILL WRONG | new, fails | money, stock or books wrong | `src/modules/sales/src/accrued.rs:259`, `src/modules/accounting/src/accrued.rs:222` |
| 6.25 Changing a skill's level erases years, note and day | STILL WRONG | fails | data lost | `src/modules/employees/src/skills.rs:380` |
| 6.21 A pass of the next revision does not renew an expired competence | STILL WRONG | fails | data lost | `src/modules/trainings/src/learning/sitting.rs:263` |
| 6.27 A pass cut off before its certificate never gets one | STILL WRONG | fails | data lost | `src/modules/trainings/src/outside/quiz.rs:194` |
| 6.18 A running contract cannot be ended on a screen | STILL WRONG | fails | work blocked | `src/modules/employees/surfaces/contracts.toml:91` |
| 6.1 Changed hours offer a taken hour again | STILL WRONG | fails | work blocked | `src/modules/appointment/src/booking/slots.rs:88`, `src/modules/appointment/src/booking/types.rs:265` |
| 6.19 Somebody who left cannot be found to be hired again | STILL WRONG | fails | work blocked | `src/modules/employees/surfaces/list.toml:26` |
| 6.5 A price rule cannot be changed or archived on its screen | STILL WRONG | none (read only) | work blocked | `src/modules/sales/surfaces/price_rules.toml:36` |
| 6.10 Reseller load and offers stop at 500 | STILL WRONG | fails | work blocked | `src/modules/dealers/src/assign.rs:578`, `src/modules/dealers/src/assign.rs:269` |
| 6.6 An archived dealer cannot be found to be restored | STILL WRONG | fails | work blocked | `src/modules/dealers/surfaces/dealers.toml:73` |
| 6.20 An outside learner never sees a lesson's words | STILL WRONG | adapted, fails | work blocked | `src/modules/trainings/src/outside/render.rs:80` |
| 6.24 A position's needs and an hour's cost have no screen | STILL WRONG | fails | work blocked | `src/modules/employees/surfaces/skills.toml:194`, `src/modules/employees/src/actions/doors.rs:786` |
| 6.8 The right to sign goes to a person only by internal id | STILL WRONG | fails | work blocked | `src/modules/esign/surfaces/rights.toml:59`, `src/modules/esign/src/matrix.rs:92` |
| 6.7 After a signing lock, one mistake locks again | STILL WRONG | fails | work blocked | `src/modules/esign/src/signing.rs:230` |
| 6.32 An archived course or workplace cannot be brought back | STILL WRONG | fails | work blocked | `src/modules/trainings/src/learning.rs:370`, `src/modules/employees/src/contracts.rs:212` |
| 6.29 A field cannot be emptied, and the save says it worked | STILL WRONG | fails | work blocked | `src/modules/trainings/src/courses.rs:209`, `src/modules/employees/src/skills.rs:250`, `src/modules/trainings/src/learning.rs:279` |
| 6.31 A reviewer whose account is closed cannot be taken off | STILL WRONG | fails | work blocked | `src/modules/feedback/src/suggestions.rs:306` |
| 6.9 The signing form has no field for the app's code | STILL WRONG | none (read only) | work blocked | `src/modules/esign/surfaces/list.toml:88` |
| 6.17 A certificate renewed in time still rings as expired | STILL WRONG | fails | wrong word or picture | `src/modules/trainings/src/courses.rs:655` |
| 6.22 A course put away stays somebody's late course | STILL WRONG | fails | wrong word or picture | `src/modules/trainings/src/assign.rs:600` |
| 6.30 A Turkish question kind in capitals becomes a scale | STILL WRONG | fails | wrong word or picture | `src/modules/feedback/src/surveys.rs:313` |
| 6.13 An archived customer stays on the public partners page | STILL WRONG | fails | wrong word or picture | `src/modules/sales/src/levels.rs:374` |
| 6.12 A late type offers a time that ends after closing | STILL WRONG | fails | wrong word or picture | `src/modules/appointment/src/booking/slots.rs:38` |
| 6.11 The portal's free times stop at 300 without a word | STILL WRONG | fails | wrong word or picture | `src/modules/appointment/src/booking/portal.rs:141` |
| 6.23 The bell rings about people who have left | STILL WRONG | fails | wrong word or picture | `src/modules/trainings/src/courses.rs:655`, `src/modules/trainings/src/assign.rs:600` |
| 6.26 A correction leaves the wrong line on the resume | STILL WRONG | fails | wrong word or picture | `src/modules/trainings/src/courses.rs:352` |
| 6.16 The weighbridge list mixes grams and kilograms | STILL WRONG | none (read only) | wrong word or picture | `src/modules/weighbridge/surfaces/list.toml:149` |
| 6.15 The quote's help describes things no screen offers | STILL WRONG | none (read only) | wrong word or picture | `src/modules/sales/help/quote.en.md:22` |
| 6.33 Two small limits in what is typed | STILL WRONG | fails | wrong word or picture | `src/modules/trainings/src/competence.rs:187`, `src/modules/feedback/src/surveys.rs:344` |
| 6.28 An outside certificate is dated by UTC | STILL WRONG | fails | wrong word or picture | `src/modules/trainings/src/outside/quiz.rs:367`, `src/modules/trainings/src/outside/quiz.rs:394` |

## Notes

### 6.1 Changed hours offer a taken hour again
The place counter is keyed by the exact start (slots.rs:88), and `update_type` checks only that closing is after opening (types.rs:265). The type's screen edits the opening hour in place, so a manager reaches this in one click. A new test shows that a customer in the portal can also book half of another customer's hour. It happens only when the opening moves by something other than a whole slot while bookings are still ahead.

### 6.2 An order from a quote loses the loyalty discount
`write_from_quote` copies the terms and lines and not `loyalty_discount`; accepting with an advance does copy it (decisions.rs:276). The test gives 120.00 where 108.00 was accepted. No screen applies a code to a quote (the only loyalty form hangs on the till's sale), so it needs `loyalty.apply` through the API or the assistant first; making the order is then an ordinary button. Fixed by fix/quote-order-keeps-loyalty (fork, not on main): its one added line in that CREATE covers the finding.

### 6.3 A revision drops the loyalty discount and the extra pages
`revise` copies lines, advance, team and chosen optional lines, and neither of these two. Both tests fail (120.00 against 108.00; no extra page). The discount is the serious half, because the code stays spent. For the pages the README says only that a revision copies the lines, so leaving them out is less clearly a fault. Both are set by an action only; no quote screen sets them. The fork's fix for 6.2 does not touch this.

### 6.4 A refused grid or combo leaves part of its lines
Each cell calls `orders::add_line` in its own transaction after only the quantities were checked. The refusal in the test is `products.variant_archived`, with one line left on the order. The grid is on the draft order's screen; the combo actions have no form. The lines left are visible on the draft and can be removed by hand, so the harm is a doubled line that nobody notices before confirming. The present main keeps the loop; its grid change only names the refused cell.

### 6.5 A price rule cannot be changed or archived on its screen
The only form that submits `sales.set_price_rule` sends no id or version, and the table has no row action. The API can change a rule. On the screen the way round is a second rule with a lower order. That stops the wrong price only while the new rule covers the same sales, and the wrong rule stays in the list for good.

### 6.6 An archived dealer cannot be found to be restored
`dealers.dealers` takes `includeArchived`, and no screen sends it. The card on the partner's screen has no button to the dealer's own screen, although its own comment promises "the way to its own screen" (partner_card.toml:2). The help says that archiving pauses access "until you restore the dealer". A saved address or the API still works.

### 6.7 After a signing lock, one mistake locks again
`note_failure` never looks at whether the lock has run out, so the first mistake afterwards is counted as the fourth. The platform's sign-in lock states and handles the opposite rule (`src/platform/src/identity/opening.rs:296`). A right password clears the count, so it costs one more wait of fifteen minutes per mistake. In this repository's own server, signing succeeds only through the annual quality report; the general signing form needs a document source that a laboratory build supplies.

### 6.8 The right to sign goes to a person only by internal id
`grant` looks the typed text up as an account id (matrix.rs:92) and the field is a plain text box. The refusal reads "Nobody here has that e-mail", which misleads further, because typing the e-mail address is what fails. The table shows the id as the person too. Granting to a role works, so signing is not blocked for everybody.

### 6.9 The signing form has no field for the app's code
The action takes a password or a code, the README counts "wrong passwords or app codes", and the form has only a required password. The annual quality report's form offers both, so the omission is not a rule. It stops only somebody whose account has no password. As in 6.7, this form can sign only in a build that supplies documents.

### 6.10 Reseller load and offers stop at 500
Both reads take the 500 lowest ids among offered and accepted rows, and a closed enquiry keeps its row. The load test fails, and a new test confirms the half the report had only read: after 500 old accepted offers, a new offer is missing from the reseller's own page, so it cannot be answered there. The load needs more than 500 rows in the whole workspace; the page needs more than 500 for one reseller, which is far rarer.

### 6.11 The portal's free times stop at 300 without a word
The function's comment names the cap, but the README, the help and the screen promise the next two weeks and nothing says that there are more. One type of 30 minutes over eight hours gives 224 times and stays under the cap; 15-minute times or several types pass it. The list's search is answered by the server over all fourteen days, so a customer who types a day finds the later ones. That makes it a missing word rather than a block.

### 6.12 A late type offers a time that ends after closing
`at + step` wraps past midnight before the check. The offered 23:00 is not only shown: a new test books it, from 23:00 to 00:00 for a type that closes at 23:30. It needs closing hours so late that the last slot crosses midnight.

### 6.13 An archived customer stays on the public partners page
`partner_groups` filters on the public mark alone, while the public reseller list asks whether the partner is still in use (`src/modules/dealers/src/directory.rs:33`). Only customers whom somebody marked public are shown. No screen sets a customer's level or that mark today, so the way in, and the report's remedy of taking the mark off by hand, are both an action.

### 6.14 Accrued revenue ignores the loyalty discount
A new test gives an order of 90.00 net, and sales hands over lines worth 100. Neither accounting nor the server's port that joins them reads the discount. The report calls it a preview, but the accrual is also posted from these figures (accounting README, "Accrued-order posting"), so the books carry the higher revenue from the cutoff until the mirror entry of the next day. It needs a discount on an order, which only the `loyalty.apply` action sets.

### 6.15 The quote's help describes things no screen offers
Lines 22, 23, 24 and 27 describe optional lines, templates, extra pages and naming a team on the quote; no screen uses `include_line`, `apply_template`, `add_extra_page`, `order_extra_pages` or `assign_team`. The quote's screen does show a team's name once one is set. Other help articles say plainly when a screen does not exist yet, so this one is out of step. An optional line made by the API has no mark on the screen or the printed quote.

### 6.16 The weighbridge list mixes grams and kilograms
`net` is given in the ticket's own unit (tickets.rs:73) and the list has no unit column. The unit is on the ticket's screen. It matters only in a workspace that writes tickets in both units; the default is kilograms.

### 6.17 A certificate renewed in time still rings as expired
Only `replaced_by` takes a record out of the bell, the Expired filter and the year's figures, and the recording form cannot set it. The help warns that recording again adds an entry and that a wrong record cannot be replaced on screen; it says nothing of a renewal ringing as expired. The year's figures also go into the annual quality report, so its count of expired certificates is too high. The certificate itself is recorded correctly.

### 6.18 A running contract cannot be ended on a screen
No screen names `employees.end_contract`, and a second contract is refused as overlapping. Payroll takes the contract's wage before the pay card's (`src/modules/payroll/src/runs.rs:665`), so typing a raise on the pay card changes nothing that is paid. Payroll's help tells people to enter the last day of a leaver's contract, which cannot be done on screen either. The API or the assistant can end it.

### 6.19 Somebody who left cannot be found to be hired again
`employees.list` answers `includeArchived`, and no screen sends it. The account screen links to a card only while that card is open (`src/modules/employees/src/actions/doors.rs:202`), and the list of accounts without a card opens nothing, so neither is a way round. The help says that leavers drop out of both lists, which is meant; that **Hire again** and **Erase personal data** then cannot be reached is not. A saved address still opens the card.

### 6.20 An outside learner never sees a lesson's words
The page reads `body` (outside/page.rs:133) and draws only the title and **Done**. The course code and the lesson title in the test were adapted. A course gets on the site only through an action, which the help says. Whoever does that sells or gives a course whose content cannot be read.

### 6.21 A pass of the next revision does not renew an expired competence
Any standing row for the person and method stops the new one, expired or not, and the README's "no second row" speaks of the same revision only. The training record is renewed, and the pass itself is kept. A manager can record the renewed competence by hand with the form's correction field, once they notice. Nothing tells them.

### 6.22 A course put away stays somebody's late course
The bell rules and the three reads look at `assignment.archived`, which nothing sets, and not at the course's own mark. Archiving is on the course editor's screen. The harm is a false reminder and a late mark that cannot be cleared.

### 6.23 The bell rings about people who have left
The report was unsure whether this is meant. The module treats leavers as out elsewhere: an assignment skips them (assign.rs:114 and :126) and My training is empty for them (assign.rs:495). The bell rules are the exception. Each notice comes once for a record and a window.

### 6.24 A position's needs and an hour's cost have no screen
Neither action is on any screen, and both gaps are now tested. The tables **What positions need** and **The gap** can only be empty for somebody who works on screens. The README says that the hour's cost is "typed by hand", and nothing says that either screen is still to come.

### 6.25 Changing a skill's level erases years, note and day
`set_skill` writes every field from the payload. The form stands on the person's card, opens empty and is named for adding or changing. The schema's own comment says "a second save moves the level". The lost values are not in the answer, so nobody is told.

### 6.26 A correction leaves the wrong line on the resume
The source of a resume line is the new record's id, so the old line is never met. Correcting a record is possible only through the action today, as the help says, and so is taking a resume line off.

### 6.27 A pass cut off before its certificate never gets one
Two transactions, and the second visit only reads. The test writes the state after the cut directly, so it proves that nothing repairs it, not how often it happens: a restart or a database error in the moment between two writes. It concerns outside courses only, which are opened by an action.

### 6.28 An outside certificate is dated by UTC
`issued_at` is formatted without a time zone in both readers. In Istanbul it affects passes between midnight and three in the morning. Outside courses only.

### 6.29 A field cannot be emptied, and the save says it worked
`null` keeps the old value and moves the version. The course's summary, which the report had only read, was tested now and fails the same way; the course's training, method and standard were read only. Contract rule 17 asks that null clears. The training form on the screen has no way to say "none" either, so a mistaken validity stays on every later record unless a day is typed.

### 6.30 A Turkish question kind in capitals becomes a scale
Rust's plain lower case is used where the platform has `fold_key` for this. It takes a line typed in capitals with one of three Turkish words. Nothing is refused, because a line of unknown kind is a scale by design. The questions cannot be changed afterwards, so the survey has to be closed and made again.

### 6.31 A reviewer whose account is closed cannot be taken off
The check for an open account stands before the statement and ignores `remove`. A closed account cannot sign in, so what remains is a name on the list, and the right to review if the account is opened again. The way round is to open the account, take the person off and close it.

### 6.32 An archived course or workplace cannot be brought back
There is no restore action for either, against contract rule 16: "An archive nobody can undo is a delete with extra steps." The course is archived on a screen; a workplace only through the action. A new course with another code is the way round for the course.

### 6.33 Two small limits in what is typed
A competence title is counted in bytes, so 120 accented letters are refused as over 200. A staff survey takes the same option twice, which the open survey refuses. Both are small.

## Shared causes

- **An action without its control on a screen:** 6.5, 6.6, 6.8, 6.9, 6.18, 6.19, 6.24 and the workplace half of 6.32. For 6.6 and 6.19 the same `includeArchived` filter that partners, products, equipment and tax already have would do.
- **The loyalty discount is copied by hand in each path:** 6.2, 6.3 and 6.14.
- **What stands is judged by `replaced_by` or `archived` on the row alone, not by the person, the course or a newer record:** 6.17, 6.21, 6.22 and 6.23.
- **A limit is applied before the rows that matter are chosen, and nobody is told:** 6.10 and 6.11.
- **A missing value and an emptied one are treated alike:** 6.25 (missing clears) and 6.29 (null keeps).
- **Several writes that belong together are separate transactions:** 6.4 and 6.27.

## What the report exaggerated

- 6.2, 6.3, 6.14: rated high or medium without a screen that puts the discount on a quote or an order; only an action does.
- 6.7 and 6.9: in this repository's own server the general signing form has no document to sign.
- 6.10: the reseller's own page needs 500 rows for that one reseller.
- 6.11: the search reaches the later days, so nothing is out of reach.
- 6.13: no screen sets the public mark, so its removal "by hand" is an action too.
- 6.20, 6.27, 6.28: all need a course opened on the site by an action.
- 6.31: a closed account can do nothing; only the list is wrong.
- Understated by the report: 6.14 reaches the books, not only a preview; 6.12 can be booked, not only offered; 6.17 raises a count in the annual quality report.

## Not in this table

Nothing.

## Not checked

- No browser was opened. What a screen shows after a refusal (6.4) and what a form sends for an empty box were not seen.
- 6.5, 6.9, 6.15 and 6.16 were read, with no test. The Turkish and German help was not read.
- 6.14 was tested as far as what sales hands over; the preview and the posting in accounting were read.
- 6.18: that payroll pays the old wage was read, not run.
- 6.27 was tested with the cut state written directly, not by a real interruption.
- 6.29: the course's training, method and standard were not tested. The purchase grid with the same loop as 6.4 was not looked at.
- The fork's branch for 6.2 was compared with main by reading; its tests were not run here.
