# Check of modules 8

Checked against `main` 00978fc8 for assets, documents, loyalty, payment, pos, procedures, recruitment and tax. Of 44 findings, 40 are STILL WRONG, 1 is FIXED ON MAIN (8.3), 1 is INTENDED (8.7) and 2 are UNCLEAR (8.36, 8.37). 53 tests were run: 50 fail for the claimed reason and 3 pass (the one for 8.3 and two control tests). Five findings (8.12, 8.16, 8.18, 8.38, 8.39) are about something that is not on a screen and were only read.

Main moved to 3b42bcb6 (#465, payments on iyzico's page) while this was written. It touches modules of this list: the tests of payment were run again there, with the same results, and the places in the files it moved were brought up to date.

| Finding | Verdict | Test run now | Weight | Place |
|---|---|---|---|---|
| 8.8 Splitting a bill loses the receipt discount | STILL WRONG | fails | money, stock or books wrong | `src/modules/pos/src/restaurant.rs:802` |
| 8.13 A guest orders a product that varies without saying which | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/pos/src/published.rs:306` |
| 8.6 A reversed sale does not give the gift card's balance back | STILL WRONG | fails | money, stock or books wrong | `src/modules/pos/src/counter/completion.rs:462` |
| 8.11 A code ignores its program's rules and a program put away | STILL WRONG | fails | money, stock or books wrong | `src/modules/loyalty/src/actions/document.rs:110` |
| 8.23 Refusing a kiosk order says nothing of money already paid | STILL WRONG | new, fails | money, stock or books wrong | `src/modules/pos/src/restaurant.rs:955` |
| 8.32 Retiring an asset before a posted month hides that month | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/assets/src/register.rs:351` |
| 8.34 A load by per cent can pick a rate whose tax is a formula | STILL WRONG | fails | money, stock or books wrong | `src/modules/tax/src/published.rs:82` |
| 8.10 Buy X get Y: no product on the form, X ignored, VAT left | STILL WRONG | fails | money, stock or books wrong | `src/modules/loyalty/src/actions/document.rs:131` |
| 8.7 A sale with an invoice can be reversed | INTENDED | fails | money, stock or books wrong | `src/modules/pos/src/counter/completion.rs:462` |
| 8.20 Part of a loyalty discount is lost when the last line is free | STILL WRONG | fails | money, stock or books wrong | `src/modules/pos/src/counter/drafts.rs:81` |
| 8.3 A reversal refused half way | FIXED ON MAIN (74d5eb24) | passes | money, stock or books wrong | `src/modules/pos/src/counter/completion.rs:466` |
| 8.25 The nightly erasure uses the first company's days for all | STILL WRONG | adapted, fails | data lost | `src/modules/recruitment/src/hiring/keeping.rs:90` |
| 8.27 Two people publish at once: one version lost, document stuck | STILL WRONG | adapted, fails | data lost | `src/modules/documents/src/documents.rs:412` |
| 8.4 A table open when the session closes is stuck | STILL WRONG | fails | work blocked | `src/modules/pos/src/counter/completion.rs:68` |
| 8.12 The session screen has no way back to it | STILL WRONG | none (read only) | work blocked | `src/modules/pos/src/actions.rs:350` |
| 8.5 After a line is taken off, a new line never reaches the kitchen | STILL WRONG | fails | work blocked | `src/modules/pos/src/restaurant.rs:584` |
| 8.1 A sale on no table cannot be sent to the kitchen | STILL WRONG | fails | work blocked | `src/modules/pos/src/restaurant.rs:608` |
| 8.2 A line discount above the limit cannot be approved | STILL WRONG | fails | work blocked | `src/modules/pos/src/approvals.rs:45` |
| 8.9 The kitchen screen: old tickets, no quantities, no button | STILL WRONG | fails | work blocked | `src/modules/pos/src/restaurant.rs:674` |
| 8.26 A company added later gets no recruitment stages | STILL WRONG | adapted, fails | work blocked | `src/modules/recruitment/src/lib.rs:146` |
| 8.24 A rejection in a second company keeps no day | STILL WRONG | adapted, fails | work blocked | `src/modules/recruitment/src/hiring/applicants.rs:224` |
| 8.18 The till's form lacks the discount limit, name and closing | STILL WRONG | none (read only) | work blocked | `src/modules/pos/surfaces/tills.toml:81` |
| 8.16 A pending transfer cannot be confirmed on any screen | STILL WRONG | none (read only) | work blocked | `src/modules/payment/src/actions.rs:359` |
| 8.35 An order goes to the printer only by its internal id | STILL WRONG | adapted, fails | work blocked | `src/modules/documents/surfaces/post.toml:136` |
| 8.38 The CV cannot be opened from any screen | STILL WRONG | none (read only) | work blocked | `src/modules/recruitment/surfaces/applicant.toml:183` |
| 8.17 Asking PayTR by hand uses up the job's turns | STILL WRONG | fails | work blocked | `src/modules/payment/src/engine/paytr.rs:1267` |
| 8.36 A second letter about the same thing is answered as sent | UNCLEAR | adapted, fails | work blocked | `src/modules/documents/src/post.rs:550` |
| 8.29 The link in the survey mail has no address | STILL WRONG | adapted, fails | work blocked | `src/modules/recruitment/src/survey.rs:302` |
| 8.28 A second survey send kills the link already mailed | STILL WRONG | adapted, fails | work blocked | `src/modules/recruitment/src/survey.rs:308` |
| 8.44 A stage put away holds the applicants in it | STILL WRONG | adapted, fails | work blocked | `src/modules/recruitment/src/hiring/stages.rs:169` |
| 8.39 An opening shows 500 applicants and no word of more | STILL WRONG | none (read only) | work blocked | `src/modules/recruitment/src/model.rs:48` |
| 8.14 The credits screen shows prices a hundred times too large | STILL WRONG | fails | wrong word or picture | `src/modules/payment/surfaces/credits.toml:64` |
| 8.21 A Z report names the wrong last receipt after 9999 | STILL WRONG | fails | wrong word or picture | `src/modules/pos/src/counter/sessions.rs:102` |
| 8.19 The customer display does not follow a discount | STILL WRONG | fails | wrong word or picture | `src/modules/pos/src/counter/drafts.rs:693` |
| 8.31 An emptied note is not cleared and reads as saved | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/assets/src/register.rs:282` |
| 8.15 A failed or half-finished sale is on no list | STILL WRONG | fails | wrong word or picture | `src/modules/pos/src/counter/receipts.rs:18` |
| 8.30 "My reading" keeps what nobody can acknowledge | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/documents/src/documents.rs:816` |
| 8.22 The codes screen's "Used on" column is always empty | STILL WRONG | new, fails | wrong word or picture | `src/modules/loyalty/src/actions/cards.rs:227` |
| 8.42 A chosen stock picture does not open its document | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/documents/src/actions.rs:674` |
| 8.41 A document cannot be handed to all accountants or owners | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/documents/surfaces/document.toml:209` |
| 8.43 Documents: lists that stop without a word | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/documents/src/post.rs:729` |
| 8.40 Record the check and Complete offered to people refused | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/procedures/surfaces/execution.toml:34` |
| 8.37 A rejected applicant is mailed the job's survey | UNCLEAR | adapted, fails | wrong word or picture | `src/modules/recruitment/src/survey.rs:342` |
| 8.33 An interview on the calendar opens "no such applicant" | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/recruitment/src/depth.rs:414` |

## Notes

### 8.1 A sale on no table can never be sent to the kitchen
The table is bound as null and compared with `NONE` (`restaurant.rs:608`), so the write is refused with `db.invalid_value`; a control test of the same sale on a table passes. The button is on every draft (`surfaces/sale.toml:159`, `when = "/sale/draft"`), so a cashier reaches it on a counter sale, an accepted kiosk order or the second bill of a split. Nothing is lost: the sale can still be paid, but the kitchen gets no ticket for it.

### 8.2 A line discount above the till's limit cannot be approved
The effect reads `array::len(sold)`, and `sold` names nothing there (`approvals.rs:45`); the manager's yes ends in `db.unexpected`. The file's own comment says what an effect is given, and `sold` is not in it. The existing test approves a receipt discount only. A receipt discount still works, and a manager may enter another price for the line. It needs an approval tier for the subject, which the help tells the owner to add.

### 8.3 A reversal that is refused half way leaves the sale reversed
Fixed by 74d5eb24 (#456), with 19f96911 (#459) on top: the state, the goods and the books are one transaction (`completion.rs:466` onward), and a reversal an older version left half done can be finished. The report's own test passes now, and `tests/reversal.rs` pins the behaviour.

### 8.4 A table still open when the session closes is stuck for good
Closing a session does not look at drafts, `open_order_of` (`restaurant.rs:484`) finds the old bill again, and an ordinary completion refuses its closed session (`completion.rs:68`). "For good" is a little too strong: where online payment is set up, a pay link can still be opened on that bill and a paid link may finish after the session closed. For cash or an ordinary card there is no way out, and no action moves or cancels a draft. Later guest orders for the table are added to the same bill.

### 8.5 After a line is taken off, a new line never reaches the kitchen
What was sent is remembered by the line's position (`restaurant.rs:584`, `:633`). A new test shows the same after a split: with the sent dish moved to the other bill, the dish that stays is taken as sent. The screen says there is nothing to send, so a dish is not cooked until somebody notices.

### 8.6 A reversed sale gives neither the gift card's balance nor the points back
Narrowed. The points are written down as meant: the help says "the loyalty points it earned stay on the card", and so do the README and the comment on `reverse` (`completion.rs:459`), all since 74d5eb24. The balance of a gift card or e-wallet that paid is named nowhere, and a new test with only a gift card shows the customer 240.00 short after the reversal. There is no screen to put it back; the top-up is an action only. A single-use code staying used was read, not tested.

### 8.7 A sale with an invoice can be reversed, and the invoice stays paid
The behaviour is as the report says, and it is written down as meant since 74d5eb24: the help says "Reversing a sale leaves three things to you: the loyalty points it earned stay on the card, an invoice made from it stays, and a payment by link is not sent back", and the README says "its invoice and a payment by link are left as they are". The books stay out of step until a person deals with the invoice, and the reversal itself does not name the invoice.

### 8.8 Splitting a bill loses the receipt discount on the part that moves
The new bill is created without the discount (`restaurant.rs:802`), while the comment above the function says the two bills together are what the one was. 324.00 becomes 348.00, and any cashier splitting a discounted bill reaches it. Fixed by fix/split-bill-keeps-discount (fork, not on main): the diff copies the discount and its product to the new bill.

### 8.9 The kitchen screen shows the oldest tickets, without quantities, and cannot move one on
All three parts hold: only cancelled tickets are left out and the order is oldest first (`restaurant.rs:674`), the text joins names only (`:708`), and no screen or client code names `pos.advance_ticket`. "For ever" means the first page of 50; the next pages can still be opened. The surface's own first line says the tickets are "ready to move on".

### 8.10 Buy X get Y never works from the screen, ignores X, and leaves the VAT to pay
A new test sends exactly what the form can send and every code is refused with `loyalty.no_product`. So from the screen no money is wrong; the feature cannot be used. The wrong amounts (one bought of two asked for, 260.00 for 240.00) need a program made through the API or the assistant. `buy_qty` is stored and never read. The shop has the same sum in `src/apps/server/src/coupon_port.rs`, which was only read.

### 8.11 A code ignores its customer, its program's rules and a program put away
The schema says a rule is "a minimum spend before it applies" (`loyalty/schema.surql:48`), yet nothing reads the rules, and `apply` does not look at `program.active`. Both are reached through the API or the assistant only: no screen adds a rule or puts a program away. The customer is on the form when a code is issued, and whether it is a limit or a label is written nowhere; that part is for a person to decide.

### 8.12 The session screen can be opened only once
Only the answer to opening a session names the screen (`pos/src/actions.rs:350`); no menu entry, list, button or link in the client does, and `pos.current_session` is used by no screen. The browser's Back button can still lead to it. A kept address, which the report names too, cannot, because the client writes no address for a screen (`surface.tsx:411`). The form has no box for the PIN, so a person with a PIN is refused with `pos.pin_needed`; no screen gives anybody a PIN, so that needs one set through the API.

### 8.13 A guest can order a product that varies without saying which
`priced_lines` (`pos/src/published.rs:306`) never reads variants, while the till refuses the same code with `pos.pick_variant`. The guest pays the bare price without the size's extra, and staff do not learn the size unless the guest writes a note. The test needed a small wrapper for a private helper; the claim is unchanged. Only workspaces that use the QR menu or kiosk with varying products are touched.

### 8.14 The credits screen shows its prices a hundred times too large
Both columns are still `format = "money"` (`credits.toml:64`, `:141`), which the client prints as it stands, while `kurus` divides first (`renderer.tsx:2509`). The amount asked from the provider is right. The report's other remark, that the buying form asks for credits and provider as free text, is fixed on main by 4eee5ecb (#454): both are choices now.

### 8.15 A failed or half-finished sale is on no list
Neither state has a completion day and neither is a draft, so the list's condition (`receipts.rs:18`) leaves both out. The cashier is still on the sale's own screen when it fails, so what is missing is finding it later: a number in the series that no list explains. A half-finished sale is picked up when the till's next session opens (`completion.rs`, `resume_at`), as the report says.

### 8.16 A pending bank transfer cannot be confirmed on any screen
No screen or client code names `payment.confirm` or `payment.refund`, and the help does not say how. The effect is smaller than the report suggests: a shop order is made and a course opens as soon as the transfer is chosen, booth forms do not offer a transfer, and an invoice's money can be recorded on the invoice by hand. What waits is an order's advance, a purchase of credits, and the payment row itself.

### 8.17 Asking PayTR by hand uses up the job's own turns
Every ask moves `asks` (`paytr.rs:1267`), whoever asked. After eleven presses the job asks no more, and a control test shows that it does ask when nobody pressed. The settings screen lists the order for a person once its page has closed, and one more press finds the payment. So the payment is late, not lost, and it takes eleven presses while one order is open.

### 8.18 The till form lacks the discount limit, the name and closing the till
The change form (`tills.toml:81`) has the default per cent, the product and the SMS text, while the comment on line 1 says a manager "renames it, closes it and opens it again" there, and `TillChange` takes all of them. The form that adds a till has no limit either, so on screen every till keeps 0% and every discount asks for an approval. The help says discounts above the limit need approval, and does not say that the limit cannot be changed on screen.

### 8.19 The customer display does not follow a discount
`apply_discount` (`drafts.rs:693`) does not touch the followed row; only opening, adding, removing, splitting and completing do. The second screen shows the old total until the next line or a reload. The till itself and the receipt are right. The tip and the loyalty code were only read.

### 8.20 Part of a loyalty discount is lost when the last line is free
The remainder is given to the last line even when it costs nothing (`drafts.rs:81`). `sales` gives it to the last line above nought. It needs a free last line and a discount that does not divide evenly, and the loss is a minor unit or two.

### 8.21 A Z report names the wrong last receipt after number 9999
The numbers are sorted as text (`sessions.rs:102`). A new test closes the session and reads the kept report: it names 9999 as the last where 10000 is. Only the session that crosses 9999 to 10000 is touched, once a year in a workspace with more than ten thousand sales. The totals are right.

### 8.22 The codes screen's "Used on" column is always empty
The list drops used codes unless `includeUsed` is sent (`cards.rs:227`), and the screen sends a page size only. A new test: a single-use code that was used is gone from the list, and a code for many uses that was used has no day. The history keeps the use, but no screen of codes shows it.

### 8.23 Refusing a kiosk order says nothing of money already paid
A new test pays a kiosk order's link and refuses the order: the payment stays done, and the list of payments to look at is empty. The guest order's screen does not show that it was paid. Staff who refuse a paid order take the guest's money without being told; the test uses the Demo provider. What the payer's page says afterwards was not checked.

### 8.24 A rejection in any company but the first keeps no day
The query compares the stage's id with the bare word `rejected` (`applicants.rs:224`), while a second company's stage is `{company}:rejected`. The test does the same in both companies: the first keeps the day and lists the person in the talent pool, the second neither. The person is still erased, but counted from the closing of the opening, so personal data is kept longer than the help promises. Reached from the ordinary Reject button in any workspace with two companies.

### 8.25 The nightly erasure uses the first company's keeping period for every company
The sweep reads one setting (`keeping.rs:90`), and the night job runs with no company of its own. The test erases an applicant after 10 days where their company keeps 30. The erasure cannot be undone. It only shows once the first company's owner has set fewer days than another's; the other way round, people are kept longer than their company chose.

### 8.26 A company added to the workspace gets no stages
The stages are sown once, for the first company (`lib.rs:146`), and a later start of the module adds none. A new test adds a stage by hand and shows that Reject and Hire are then both refused with `db.invalid_value`, since only sowing makes those two stages. So recruitment does not work in any later company.

### 8.27 Two people publish a version at once
The version is only checked before the write (`documents.rs:412`). In 7 of 10 rounds both were told it worked, and each of those documents then refused every later version with `db.duplicate`. It needs two publishings in the same moment, so it is rare, but the document stays stuck and one person's version is gone. Fixed by fix/document-publish-at-once (fork, not on main): the diff checks the version inside the transaction. It does not repair documents already stuck.

### 8.28 Sending a survey a second time kills the link already mailed
The new link's digest replaces the old one, and the outbox drops the second mail because its kind, subject and address are the same (`survey.rs:308`, result thrown away). The test opens the mailed link after the first send and not after the second. No screen sends or writes a survey, so this comes from the API or the assistant, or from a stage that sends it followed by such a send.

### 8.29 The link in the survey mail has no address
The mail says `/#survey=...` (`survey.rs:302`), while other mailed links are built from the workspace's address. The applicant cannot open it. Surveys are set up through the API or the assistant only, but once a stage carries one, the ordinary "To the next stage" button sends this mail.

### 8.30 "My reading" keeps documents nobody can acknowledge any more
The list takes every reading without an acknowledgement (`documents.rs:816`), whatever version or state. The test shows the row listed, the button not offered, and the action refused with `documents.not_yours_to_acknowledge`; a recalled document stays listed too. If the new version is handed to the same person, the old row stays beside the new one.

### 8.31 An emptied note is not cleared, and the screen says it was saved
The client sends null for an emptied box, and `Option<String>` reads that as "not named" (`assets/src/model.rs:164`, `register.rs:282`). The module contract's rule 17 asks for the other reading. The test also shows the salvage value unchanged, which the report had only read; that one can be set to 0 instead, and a note can be overwritten.

### 8.32 Retiring an asset on a day before a posted month hides that month
Only the day of acquisition is asked (`register.rs:351`), and the plan stops at the month of retirement even where it is in the books (`plan.rs:190`). The books keep 333.33 that the asset's screen does not show, and a retired asset is final. The README says there is no month from the retirement on and also that a month in the books keeps its amount; for this case the two do not fit. Whether to refuse the day, show the month or reverse the entry is a decision.

### 8.33 An interview on the calendar opens "There is no such applicant"
The row carries the interview's id with the applicant's screen (`depth.rs:414`), although the comment above says "Each opens the applicant". The help says the screens do not let anybody schedule interviews yet, so today it needs one made through the API or the assistant.

### 8.34 A load by per cent can pick a rate whose tax is a formula
`rate_at` (`tax/src/published.rs:82`) takes the first rate by code at that per cent. The comment and a test pin "the first by code", but neither mentions a rate with a formula. The one caller for sales is the import of invoices from another program (`erp_import/src/invoices.rs:397`). It needs a formula rate with the same per cent and an earlier code. The wrong amount on a loaded invoice was only read.

### 8.35 An order goes to the printer only by its internal id
The box is a text box and the action reads it as the record's id (`post.toml:136`, `post.rs`, `print_order`). The order's number is refused with "not in this workspace". The client keeps a screen's id in the browser's history and not in the page's address (`surface.tsx:411`), so a person has no ordinary way to learn it. It needs a print service set up.

### 8.36 A second letter about the same thing is answered as sent
The module's test file says a letter "leaves once", and a test there says a second post of the same subject is the dispatch already stored; the comment on `stored` gives a second click as the reason. Nothing says what is meant when the address or the service differs. The invoice's own screen always names the invoice, so a person who corrects a wrong address there is answered with success and no letter leaves. To decide: may one record be posted twice, and if not, should the second be refused with a word? A new test shows the same for one file and two people when no subject is given, but a fresh upload gets an id of its own, so that needs the same file id again.

### 8.37 A rejected applicant is mailed the job's survey
The send takes every applicant with an address who has not answered (`survey.rs:342`), and the action's comment says "its applicants who have not answered it". Nothing says whether the rejected and the hired are meant. To decide: only those still in an open stage, or all. Reached through the API or the assistant only.

### 8.38 The CV cannot be opened from any screen
`cv` is on the form that adds an applicant and on no screen that shows one; no recruitment action answers a file for download. The file is kept.

### 8.39 An opening shows 500 applicants and does not say there are more
The server answers `applicantsCursor` (`model.rs:48`), and neither the client nor a surface reads it. The page of 500 is deliberate; the missing word and next page are not explained. Only an opening with more than 500 applicants is touched.

### 8.40 Record the check and Complete are offered to people who may not use them
Both are shown on `/execution/open` (`execution.toml:34`, `:63`), and the action refuses anybody but the operator with `procedures.not_the_operator`. The test takes the condition from the screen file and the answer from the action. Review and Approve have flags of their own already. Nothing goes wrong beyond a filled form being refused.

### 8.41 A document cannot be handed to all accountants or all owners
The five roles are `Role::ALL`, and the form offers three of them and everybody (`document.toml:209`). The action takes the other two. A person can still hand it to each one by name.

### 8.42 A chosen stock picture does not open its document
The one call without `screen:` (`documents/src/actions.rs:674`); the client ignores such a name (`surface.tsx:1835`). The document is made, and a second click makes a second one. It needs the stock library's key.

### 8.43 Documents: lists that stop without a word
Fifty of 51 dispatches with no word of the rest, and the 1,001st folder is not found by a search, because the limit comes first (`documents.rs:518`). The 200 contracts on a partner's card (`contracts.rs:141`) were only read, and all contracts are in the contracts list. The first is ordinary; the other two need unusual amounts.

### 8.44 A stage put away holds the applicants in it
`archive_stage` (`stages.rs:169`) does not look for applicants, and `next_open` then finds no place to go on from. The applicant can be rejected, and bringing the stage back frees them. No screen puts a stage away, so it comes from the API or the assistant.

## Shared causes

- Only the first company is thought of: 8.24, 8.25, 8.26.
- A line is known by its position and not by an id of its own: 8.5, also after a split.
- An action exists and no screen reaches it or its answer: 8.9, 8.12, 8.16, 8.18, 8.22, 8.38, 8.39, and partly 8.10.
- Undoing or refusing a document does not look at the money or records beside it: 8.6, 8.7, 8.23. A gift card, an invoice and a link payment each need the same question asked.
- "Once" is decided by what a letter or mail is about and not by what changed in it, and the caller is not told: 8.28, 8.36.
- Missing, null and `NONE` are taken for each other: 8.1, 8.31.
- Lines are not checked in full before the discount is worked out: 8.10, 8.11, and the same sums stand a second time in the shop's host.
- Whole bills are copied field by field: 8.8. The fork's fix notes that a loyalty discount and the tip stay on the first bill.

## What the report exaggerated

- 8.4: not "for good" where a pay link can be opened on the bill.
- 8.6: the points are documented as staying; only the balance, and perhaps the used code, are left.
- 8.7: documented as left to the person.
- 8.9: the tickets are off the first page, not gone.
- 8.10 and 8.11: the wrong money needs a program, a rule or a put-away made through the API or the assistant.
- 8.12: the browser's Back button still leads there.
- 8.14: the free-text part is fixed.
- 8.16: shop orders and courses do not wait for the confirmation.
- 8.17: late, and only after eleven presses.
- 8.28, 8.29, 8.33, 8.37, 8.44: no screen sets these up today.

## Not in this table

None.

## Not checked

- No browser test was run: 8.12, 8.14, 8.16, 8.18, 8.19, 8.38, 8.39 and 8.42 rest on the screen files, the client's code and the actions' answers.
- The shop's own coupon sum (8.10, 8.11), the wrong amount on an imported invoice (8.34) and the reading of a purchase receipt (8.34) were read and not run.
- What the payer's page says after a refused kiosk order (8.23), and the same with a real provider.
- The pay link as a way out for a table of a closed session (8.4) was read and not run.
- A cancelled order's loyalty discount (named in the report under 8.6) was not looked at.
- The existing test suites were not run, only the temporary tests. The Turkish and German texts were not read.
- The two fork fixes were read, not run.
