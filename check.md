# Check of modules 1

Checked on main at 00978fc8, eight commits after the report. Of its 30 findings, 29 are still wrong, none is fixed on main, none is intended, and 1 is for a person to decide. Tests were run now for 28 of the 30 findings, and all 28 still fail. In all 39 tests were run: 34 from the report and 5 new ones, one of them a control that passes. The other 38 fail at the claimed assertion. The report does not quote its helpers outside invoice, so they were written anew from the modules' own test files. "Adapted" means that one call had changed its arguments since, nothing else.

In the weight column, a report that works out wrong amounts counts as books wrong. A list that only hides a row counts as a wrong picture.

Main moved to 3b42bcb6 (#465, payments on iyzico's page) while this was written. It touches none of these modules, so nothing was run again for it.

| Finding | Verdict | Test run now | Weight | Place |
|---|---|---|---|---|
| 1.3 A draft moved from a customer abroad to one at home keeps 0% VAT | STILL WRONG | fails | money, stock or books wrong | `src/modules/invoice/src/fiscal.rs:284`, `src/modules/invoice/src/invoices/editing.rs:92` |
| 1.4 Receivables aging groups by the printed name | STILL WRONG | fails | money, stock or books wrong | `src/modules/invoice/src/collections/book/receivables.rs:99` |
| 1.11 A second company cannot load its opening balance for the same day | STILL WRONG | fails | money, stock or books wrong | `src/modules/erp_import/src/plan/store.rs:47`, `src/modules/erp_import/schema.surql:27` |
| 1.2 Taking an advance's line off a draft loses the advance | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/invoice/src/invoices/editing.rs:293` |
| 1.5 Profit by product and customer counts invoices the ledger leaves out | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/invoice/src/posting.rs:878` |
| 1.7 Payment days typed after a payment term leave the installments behind | STILL WRONG | fails | money, stock or books wrong | `src/modules/invoice/src/invoices/editing.rs:92`, `src/modules/invoice/src/terms.rs:207` |
| 1.21 Maintenance cost "until" a day counts work never done | STILL WRONG | fails | money, stock or books wrong | `src/modules/equipment/src/reliability.rs:180` |
| 1.22 Archiving a part takes its past cost out of the machine's total | STILL WRONG | fails | money, stock or books wrong | `src/modules/equipment/src/reliability.rs:176` |
| 1.12 The SMS settings screen cannot store a key that works | STILL WRONG | fails | work blocked | `src/modules/communication/surfaces/sms.toml:79`, `src/modules/communication/src/sms.rs:321` |
| 1.13 Saving one SMS setting turns SMS off, or fails | STILL WRONG | fails | work blocked | `src/modules/communication/src/sms.rs:289`, `src/modules/communication/surfaces/sms.toml:55` |
| 1.16 A draft or cancelled vendor bill is counted as owed | STILL WRONG | fails | work blocked | `src/modules/erp_import/src/invoices.rs:274` |
| 1.25 A workbook with a number such as 2.375 is refused as a whole | STILL WRONG | fails | work blocked | `src/modules/erp_import/src/xlsx.rs:53`, `src/modules/erp_import/src/xls.rs:131`, `src/modules/erp_import/src/sheet.rs:244` |
| 1.10 Logging a mail on a partner always answers an error | STILL WRONG | fails | work blocked | `src/modules/communication/src/addin.rs:80` |
| 1.8 The European files name an exemption without its reason | STILL WRONG | fails | work blocked | `src/modules/invoice/src/files/ubl.rs:172`, `src/modules/invoice/src/files/cii.rs:220` |
| 1.20 An expertise can only be given by typing an internal account id | STILL WRONG | fails | work blocked | `src/modules/livechat/surfaces/rules.toml:128`, `src/modules/livechat/src/parity.rs:391` |
| 1.6 A line added while another is taken off blocks the draft | STILL WRONG | fails | work blocked | `src/modules/invoice/src/invoices/editing.rs:219`, `:293` |
| 1.23 The 501st message in a chat is kept but answered as refused | STILL WRONG | fails | work blocked | `src/modules/livechat/src/chat/conversations.rs:354`, `src/modules/livechat/src/chat/messages.rs:112` |
| 1.26 An amount in a currency format with red negatives is read as a day | STILL WRONG | fails | work blocked | `src/modules/erp_import/src/sheet.rs:436` |
| 1.1 Searching the receivables hides open invoices behind paid ones | STILL WRONG | fails | wrong word or picture | `src/modules/invoice/src/collections/book.rs:50`, `src/modules/invoice/src/collections/book/receivables.rs:45` |
| 1.14 A waiting site chat disappears behind 500 newer ones | STILL WRONG | fails | wrong word or picture | `src/modules/livechat/src/chat/conversations.rs:375` |
| 1.27 Saying "done" twice moves the maintenance plan on again | STILL WRONG | fails | wrong word or picture | `src/modules/equipment/src/actions/maintenance.rs:203` |
| 1.15 A closed chat opens again when the visitor answers the bot | STILL WRONG | fails | wrong word or picture | `src/modules/livechat/src/chat/bot.rs:188`, `src/modules/livechat/src/chat/messages.rs:158` |
| 1.19 A staff card drops the overdue jobs first and does not say so | STILL WRONG | fails | wrong word or picture | `src/modules/work_orders/src/jobs.rs:678`, `src/modules/work_orders/surfaces/of_card.toml:18` |
| 1.24 Two searches do not find a name that starts with a dotted capital I | STILL WRONG | fails | wrong word or picture | `src/modules/personnel/src/annual_leave.rs:344`, `src/modules/livechat/src/chat/conversations.rs:383` |
| 1.18 Site chats are routed to an account that is closed | STILL WRONG | fails | wrong word or picture | `src/modules/livechat/src/parity.rs:473` |
| 1.17 A first question that is too long leaves an empty chat behind | STILL WRONG | fails | wrong word or picture | `src/modules/livechat/src/chat/conversations.rs:110` |
| 1.30 Finished maintenance work is on no list | UNCLEAR | none (read only) | wrong word or picture | `src/modules/equipment/src/actions/maintenance.rs:267`, `src/modules/equipment/surfaces/requests.toml:9` |
| 1.28 Work opened from a fault has no stage | STILL WRONG | fails | wrong word or picture | `src/modules/equipment/src/faults.rs:302` |
| 1.9 Two inputs crash instead of being refused | STILL WRONG | fails | wrong word or picture | `src/modules/invoice/src/invoices.rs:228`, `src/modules/invoice/src/collections/returns.rs:165` |
| 1.29 Closed jobs and resolved faults still offer their fields for editing | STILL WRONG | none (read only) | wrong word or picture | `src/modules/work_orders/surfaces/order.toml:256`, `src/modules/equipment/surfaces/fault.toml:124` |

## Notes

### 1.1 Searching the receivables hides open invoices behind paid ones
The search takes the first N issued invoices, oldest first and paid ones included (`collections/book.rs:50`), and only then drops the paid ones (`receivables.rs:45`), with no next page. The comment there explains the limit by cost and does not say that rows may be missed. The receivables screen reaches it with N = 200, so a search needs more than 200 matching invoices before anything is hidden. The palette is said to ask for 3, which was not checked here. The list without a search, the totals and the books are right.

### 1.2 Taking an advance's line off a draft loses the advance
The delete at `editing.rs:293` does not look at the kind of the line and leaves the mark that the advance is used. In the test the customer paid 60 of 120, and the issued invoice asks 120. No screen offers removing a line, so only a caller of the action `invoice.remove_line` reaches it, and throwing the draft away repairs it. Fixed by fix/final-invoice-keeps-advance (fork, not on main), which refuses to remove such a line.

### 1.3 A draft moved from a customer abroad to one at home keeps 0% VAT
`fiscal.rs:284` rewrites the lines at issue only when the customer has a fiscal position, and an ordinary customer at home has none. The invoice was issued at KDV0 with exemption 301 and no VAT. The customer is an ordinary editable field of the draft (`surfaces/invoice.toml:334`), so anybody who corrects the customer reaches it. The draft shows the zero VAT before it is issued, so it can be noticed; afterwards the invoice is frozen. The same holds for any line written under one customer's position and then moved to a customer without one (read, not run).

### 1.4 Receivables aging groups by the printed name
The key is the name copied onto the invoice (`receivables.rs:99`), while the credits in the same file go by the customer (`receivables.rs:67`). Both tests fail: a renamed customer has two rows, and two customers of one name share one row under the first one's id. The aging screen shows it with ordinary use. The invoices, the ledger and the total of all rows are right; only the split by customer is wrong.

### 1.5 Profit by product and customer counts invoices the ledger leaves out
`sold` (`posting.rs:878`) has no condition on invoices brought from another program, and `to_post` (`posting.rs:398`) leaves them out. The comment on `sold` promises that its lines meet the books. Accounting's profitability screen takes its total from the ledger and its rows from `sold` (`src/modules/accounting/src/profit.rs`), which was read and not run. It needs a workspace that imported invoices and a period that holds their dates. The ledger itself is right.

### 1.6 A line added while another is taken off blocks the draft
`remove_line` renumbers the lines it read before and does not wait its turn, and `add_line` numbers by counting (`editing.rs:219`). The test hit it in the first round: positions 1, 2, 4, and then every new line is refused as a duplicate. It needs two calls at the same moment, and no screen offers removing a line. Removing any line repairs the numbers. Fixed by fix/invoice-line-turns (fork, not on main).

### 1.7 Payment days typed after a payment term leave the installments behind
The issued invoice says 30 October in its installment and 29 November as its due day. The module README says that a term "sets that day to the latest installment and keeps the schedule on the invoice", so the two are meant to agree. The payment days are editable on the draft (`surfaces/invoice.toml:336`), but the term itself can only be put on by an action. Which of the two wins is a choice, but both cannot stand.

### 1.8 The European files name an exemption without its reason
Both writers put category E in the VAT total and neither writes the code or the text of the reason (`ubl.rs:172`, `cii.rs:220`). The invoice screen has a download button for these files, and an invoice to a customer abroad is such a case. The rule asking for a reason (BR-E-10) is known from the standard, and no validator was run, so that a receiver refuses the file is likely but not shown.

### 1.9 Two inputs crash instead of being refused
Both still panic: the sum of days at `invoices.rs:228` and the cut at the third byte at `returns.rs:165`. The first needs an absurd number of days. The second needs a 16-byte number with a two-byte letter exactly across the third byte. Nothing is written. What the person sees of the crash was not looked into, so this is minor.

### 1.10 Logging a mail on a partner always answers an error
The answer is read from the first statement, which is the `LET` (`addin.rs:80`), so the call always ends with a server error although the row is kept. The documented mail add-in is the caller (`docs/addin/README.md`), and no screen is. A retry keeps the mail again. For a partner that does not exist nothing is stored, and only the reason is lost. Fixed by fix/partner-mail-log-answer (fork, not on main).

### 1.11 A second company cannot load its opening balance for the same day
The mark is looked up and kept unique by kind and day only (`store.rs:47`, `schema.surql:27`). Other figures are refused with `erp_import.disagrees`; the same figures are answered "left" and nothing is posted for the second company. The report only read the invoice part. A new test shows it: an invoice whose External ID was loaded in one company is answered "left" in the other and is not written there. The README says "one External ID per kind", but it also keeps every dry run to its company, and `tests/company.rs` pins that an invoice number is free in another company. It needs a workspace with two companies that both import.

### 1.12 The SMS settings screen cannot store a key that works
`sms.rs:321` splits the key at a line break, and the only box is a one-line password box (`sms.toml:79`). The screen then says that SMS is configured, and each message is refused with `sms.keys_missing`. The help and the box's example speak of one key. The action itself accepts the two values, so SMS can be set up through the API.

### 1.13 Saving one SMS setting turns SMS off, or fails
The boxes have no default, and `withDefaults` in `src/apps/web/src/checks.ts:119` sends only typed values and declared defaults. An absent switch reads as off, and an absent sender ends in `db.unexpected` with status 500. Only the owner reaches it, on the SMS screen, and the card above the form shows afterwards that the channel is off. Fixed by fix/sms-setting-saved-alone (fork, not on main), which covers the server and the form.

### 1.14 A waiting site chat disappears behind 500 newer ones
The 500 newest are read first, and state and search are applied after that (`conversations.rs:375`). Nothing says that something is missing, because `nextCursor` is always null. It needs 500 chats that are newer than the waiting one, so it is for a busy site or an old offline message. The chat itself is kept.

### 1.15 A closed chat opens again when the visitor answers the bot
Closing does not end the bot (`messages.rs:158`), and the hand-over writes the state without looking at the one that stands (`bot.rs:188`). The README says "Closing is final", and the help says that a closed chat cannot be reopened. The site page draws the bot's question whatever the state (`src/apps/server/src/livechat.rs:321`). It needs a bot script with a hand-over, and a chat closed before the visitor finished it.

### 1.16 A draft or cancelled vendor bill is counted as owed
The residual is added before the status is looked at (`erp_import/src/invoices.rs:274`), while a customer invoice is checked a few lines below. The report's test stopped at the draft; a new test shows the same for a cancelled bill, and a control with only the posted bill passes. The opening is refused, so no wrong entry is posted. Taking those bills out of the file is a way round it.

### 1.17 A first question that is too long leaves an empty chat behind
The text is checked at `conversations.rs:110`, after the conversation was written. The README says that a refused opening leaves no channel behind. The site's box has no maximum length, so a visitor with more than 2,000 characters reaches it. The harm is an empty row in the operators' list and one of the twenty openings a minute.

### 1.18 Site chats are routed to an account that is closed
`parity.rs:473` picks the operator with the fewest open chats and does not ask whether the account can sign in. The product's own chat page has no field for an expertise, so routing works only for a form that sends that field itself. Together with 1.20 few workspaces can use it today. The chat stays in the common list, so it is not lost.

### 1.19 A staff card drops the overdue jobs first and does not say so
`ORDER BY due_on` puts jobs without a day first (`jobs.rs:678`), and the card has no part that shows `more`. The existing test pins the answer of the action, not the order or the screen. It needs a person with more than 50 open jobs, many of them without a due day. The full list of work orders has every job.

### 1.20 An expertise can only be given by typing an internal account id
The box is free text (`rules.toml:128`), and the server looks the text up as an account id only (`parity.rs:391`). The product's own screen walk skips this form because it "cannot invent the id". The test asks for an e-mail address to be taken, which is one way to fix it; a person picker would be another. Refusing an unknown account is right. Someone who gets the id from elsewhere can still use the form.

### 1.21 Maintenance cost "until" a day counts work never done
An empty done day passes `done_on <= $to` (`reliability.rs:180`). The README and the screen speak of the days "the work was done". Only the case with "until" filled in and "from" empty is wrong. The number of requests is too high, and the cost is too high only when unfinished work already carries a cost (that part was read, not run).

### 1.22 Archiving a part takes its past cost out of the machine's total
Archived instruments are not read for the tree (`reliability.rs:176`), so 49.50 became 0 in the test. The README promises the cost "with every part below it" and that the requests of an archived instrument stay, with no exception for the total. The stored costs are kept, and only the "with parts" figure on the reliability screens is wrong. Bringing the part back restores it.

### 1.23 The 501st message in a chat is kept but answered as refused
The message is written at `messages.rs:112`, and the read that builds the answer then refuses the chat (`conversations.rs:354`). The report only read the operator's side. A new test shows it: a reply past the limit is kept and answered with an error, and so is a close, which does take effect. Refusing the read is on purpose; keeping the words and saying no is not. Chats of 500 messages are rare.

### 1.24 Two searches do not find a name that starts with a dotted capital I
Both compare with plain lower case (`annual_leave.rs:344`, `conversations.rs:383`), and both tests fail. The person picker for annual leave and the chat list are ordinary screens. Typing the rest of the name finds the person, and nothing is stored wrongly.

### 1.25 A workbook with a number such as 2.375 is refused as a whole
The numbers of a workbook go through the rule for text files (`xlsx.rs:53`, `xls.rs:131`). The report only read the `.xls` side; a new test shows that it fails too. It holds only for columns read as numbers (quantity, price, tax, amounts) and for numbers of one to three digits before the point that do not start with 0. So 0.375 and 1234.375 are read. The whole file is refused and nothing wrong is written.

### 1.26 An amount in a currency format with red negatives is read as a day
A format that holds a "d" and a "y" anywhere counts as a day (`sheet.rs:436`), also when they stand in "[Red]" and "[$TRY]". The test reads 1250 as 1903-06-03. The report says that the row is then refused as not a number, which was not run. How common such a format is in real exports is not known.

### 1.27 Saying "done" twice moves the maintenance plan on again
`maintenance.rs:203` counts the next day from today whenever the target is done, also for work that was done already. The help says that the next due day counts from the day the work was done. The picker on the move screen lists open work only, so it needs the API or a second screen left open. It is not only a picture: the stored next due day of the plan moves later, and the next service comes late.

### 1.28 Work opened from a fault has no stage
The write at `faults.rs:302` sets no stage, while work made by hand gets the first one. The button on a fault's screen reaches it. The state is right, and the first move sets a stage, so only the stage column is empty until then.

### 1.29 Closed jobs and resolved faults still offer their fields for editing
Both cards name an `update` with no `when` (`order.toml:256`, `fault.toml:124`). The web client offers a box for each such row whatever the record's state (`src/apps/web/src/components/detail.tsx:122`). The server refuses a change to a resolved fault (`schema.surql:458` of equipment, pinned by `tests/faults.rs:300`), and the README of work orders says that a closed job takes no change. Nothing is stored wrongly; the person types for nothing. No browser was opened.

### 1.30 Finished maintenance work is on no list
The list leaves out done and cancelled work unless `includeClosed` is sent (`maintenance.rs:267`), and no screen sends it. The same action feeds the picker on the move screen, where open work only is right. "On no list" is too strong: the calendar shows done work that has a due day, a fault shows its work's state, and the costs are on the reliability screen. The screen does have a "Done on" column that can never hold a value. To decide: should the list of maintenance work offer finished work, by a filter or on a page of its own, or stay a list of open work without that column?

## Shared causes

- 1.2 and 1.6 are both in `remove_line`: it looks neither at what the line is nor at what changed since it read the draft.
- 1.3 and 1.7 are both in the draft's `update`: a field is changed, and what was worked out from it earlier (the lines' VAT, the installments) is left as it was.
- 1.1, 1.14 and 1.19 cut a list first and filter, order or tell afterwards.
- 1.12 and 1.13 are the same SMS form. 1.13's fix in the fork does not mend 1.12.
- 1.17 and 1.23 write first and check afterwards.
- 1.18 and 1.20 are the same routing by expertise.
- 1.21 and 1.22 are the same query of the reliability screen.
- 1.25 and 1.26 are both in how a workbook's numbers are read.

## What the report exaggerated

- 1.1: on the receivables screen it takes more than 200 matching invoices.
- 1.2 and 1.6: no screen reaches them, and 1.6 also needs two calls at once. The report says so, but lists them near the top.
- 1.9: both inputs are very unlikely.
- 1.18: the product's own chat page never asks for an expertise.
- 1.21: the cost is wrong only when unfinished work already carries a cost.
- 1.25: only numbers of one to three digits before the point, not starting with 0, and only in number columns.
- 1.30: finished work can be seen in some other places, so "on no list" holds for the list of maintenance work only.

The report was too careful in 1.11, 1.16, 1.23 and 1.25: the parts it had only read are now shown by a test.

## Not in this table

Nothing.

## Not checked

- No browser was opened, so what the screens show and send was read from their descriptions and the web client.
- 1.29 and 1.30 have no test.
- The profitability screen of 1.5 was read, not run.
- No validator was run on the files of 1.8.
- What a person sees after the crash of 1.9 was not looked into.
- How many rows the palette asks for in 1.1 was not checked.
- For 1.20 not every screen of the product was searched for one that shows an account's id.
- The fork's four fixes were read against these findings, not built or run here.
- `_template` and `country` have no finding in the report, and they were not read again.
- No other test of these modules was run.
