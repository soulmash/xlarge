# Check of modules 5

Accounting, calibration, currency, expense, manufacturing, qms, repair and uom, checked at main 00978fc8. 37 findings are still wrong, 6 are fixed on main, 0 are intended and 0 are unclear. 43 tests were run now: 39 of the report's 40 (two with a small change) and four new ones; 37 fail and 6 pass. The report's one test for 5.27 is replaced by two of the new ones, one for each half.

Main moved to 3b42bcb6 (#465, payments on iyzico's page) while this was written. It touches none of these modules, so nothing was run again for it.

| Finding | Verdict | Test run now | Weight | Place |
|---|---|---|---|---|
| 5.2 A claim settled from an advance can still be paid in full | STILL WRONG | fails | money, stock or books wrong | `src/modules/expense/src/claims.rs:862` |
| 5.4 An expense in lira is written on a euro order as the same number of euros | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/expense/src/reinvoice.rs:263` |
| 5.29 A sale of a kit ignores how many kits the bill yields | STILL WRONG | fails | money, stock or books wrong | `src/modules/manufacturing/src/making/confirming.rs:267` |
| 5.6 Two lines on one account in one entry are each checked alone against a blocking budget | STILL WRONG | fails | money, stock or books wrong | `src/modules/accounting/schema.surql:264` |
| 5.25 A work centre is looked up by its code alone, so another company's centre is used | STILL WRONG | fails | money, stock or books wrong | `src/modules/manufacturing/src/making/confirming.rs:90` |
| 5.10 An order added to one already accrued is not accrued, and the answer is a success | STILL WRONG | fails | money, stock or books wrong | `src/modules/accounting/src/accrued.rs:780` |
| 5.36 A product received for repair cannot be given back once the repair is cancelled | STILL WRONG | fails | money, stock or books wrong | `src/modules/repair/src/customer.rs:369` |
| 5.35 A serial typed in small letters loses its warranty | STILL WRONG | fails | money, stock or books wrong | `src/modules/repair/src/orders.rs:388` |
| 5.14 Emptying VAT, note or re-invoice product says it saved and changes nothing | STILL WRONG | fails | money, stock or books wrong | `src/modules/expense/src/model.rs:363` |
| 5.5 The Pay form sends 102 for a claim paid by company card | STILL WRONG | fails | money, stock or books wrong | `src/modules/expense/surfaces/claim.toml:92` |
| 5.18 A hand entry on a customer's or supplier's account cannot name them | STILL WRONG | none (read only) | money, stock or books wrong | `src/modules/accounting/surfaces/entries.toml:20` |
| 5.16 A receipt total of "1,250" is read as 1.25 | STILL WRONG | fails | money, stock or books wrong | `src/modules/expense/src/receipts.rs:40` |
| 5.39 A planning suggestion pressed twice at once makes two orders | STILL WRONG | fails | money, stock or books wrong | `src/modules/manufacturing/src/planning.rs:264` |
| 5.3 A refused re-invoice leaves lines on the customer's order, and the retry writes them again | FIXED ON MAIN (19f96911) | adapted, passes | money, stock or books wrong | `src/modules/expense/src/reinvoice.rs:253` |
| 5.13 A draft invoice from another company's claim is written in the current company | FIXED ON MAIN (00978fc8) | passes | money, stock or books wrong | `src/modules/expense/src/reinvoice.rs:218` |
| 5.38 Receiving a unit twice at the same moment puts two in stock | FIXED ON MAIN (19f96911) | passes | money, stock or books wrong | `src/modules/repair/src/customer.rs:343` |
| 5.26 A calibration certificate is recorded on another company's instrument with the same code | STILL WRONG | fails | data lost | `src/modules/calibration/src/actions.rs:69` |
| 5.31 Scrap typed without a reason is dropped without a word | STILL WRONG | fails | data lost | `src/modules/manufacturing/src/floor.rs:409` |
| 5.1 One document over a blocking budget stops the whole posting run | STILL WRONG | fails | work blocked | `src/modules/accounting/src/posting/run.rs:234` |
| 5.28 One product with two active bills stops planning for every product | STILL WRONG | fails | work blocked | `src/modules/manufacturing/src/planning.rs:117` |
| 5.22 Cancelling an order while a run is open locks its work centre for good | STILL WRONG | fails | work blocked | `src/modules/manufacturing/src/actions/definitions.rs:356` |
| 5.23 Finishing an order with a long team name moves the goods and leaves the order stuck | STILL WRONG | fails | work blocked | `src/modules/manufacturing/src/making/completing.rs:312` |
| 5.37 A repair opened without a customer can never get one | STILL WRONG | fails | work blocked | `src/modules/repair/src/model.rs:153` |
| 5.30 A bill that does not divide evenly asks for a hair more than there is | STILL WRONG | fails | work blocked | `src/modules/manufacturing/src/making/confirming.rs:73` |
| 5.11 One deferral in a closed month stops all the others | STILL WRONG | fails | work blocked | `src/modules/accounting/src/deferral.rs:381` |
| 5.7 A reversal uses up a cost centre's budget instead of giving it back | STILL WRONG | fails | work blocked | `src/modules/accounting/schema.surql:265` |
| 5.9 A new budget cannot be given its first line from the screen | STILL WRONG | fails | work blocked | `src/modules/accounting/surfaces/budgets.toml:90` |
| 5.12 The profile change form does not offer 39 posting profiles | STILL WRONG | fails | work blocked | `src/modules/accounting/surfaces/profiles.toml:47` |
| 5.34 Bill 501 is not seen by the supply of a sale or by the subcontracting picker | STILL WRONG | fails | work blocked | `src/modules/manufacturing/src/published.rs:58` |
| 5.33 Planning proposes to make a kit that can never be confirmed | STILL WRONG | fails | work blocked | `src/modules/manufacturing/src/planning.rs:66` |
| 5.15 The 51st budget line is saved and answered with an error | STILL WRONG | fails | work blocked | `src/modules/accounting/src/budget.rs:535` |
| 5.41 A work centre's minutes a day cannot be emptied | STILL WRONG | fails | work blocked | `src/modules/manufacturing/src/making/work_centres.rs:114` |
| 5.20 A receipt cannot be added to an expense line that exists | STILL WRONG | none (read only) | work blocked | `src/modules/expense/surfaces/line.toml:63` |
| 5.32 Merging two drafts asks for a number and wants an id | FIXED ON MAIN (4eee5ecb) | fails | work blocked | `src/modules/manufacturing/surfaces/order.toml:221` |
| 5.24 The steps of a batch record cannot be recorded or verified from the screen | FIXED ON MAIN (4eee5ecb) | passes | work blocked | `src/modules/manufacturing/src/model.rs:914` |
| 5.8 Budgets of two periods on one account each show the spending of both | STILL WRONG | fails | wrong word or picture | `src/modules/accounting/src/budget.rs:214` |
| 5.27 A batch's tree and taking an order apart mix two companies' orders of the same number | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/manufacturing/src/making/genealogy.rs:101` |
| 5.42 The floor, OEE and causes screens stop at 200 work centres, inactive ones counted | STILL WRONG | fails | wrong word or picture | `src/modules/manufacturing/src/floor.rs:614` |
| 5.17 The cost centre search does not find names whose non-English letters differ in case | STILL WRONG | fails | wrong word or picture | `src/modules/accounting/src/analytic.rs:243` |
| 5.19 Screens show a record id where a name or code is meant | STILL WRONG | none (read only) | wrong word or picture | `src/modules/accounting/surfaces/analytic.toml:107` |
| 5.21 The unit list shows a stored code for what a unit measures | STILL WRONG | none (read only) | wrong word or picture | `src/modules/uom/surfaces/list.toml:50` |
| 5.43 Labour on a repair or a service job takes the VAT code as free text | STILL WRONG | none (read only) | wrong word or picture | `src/modules/repair/surfaces/order.toml:251` |
| 5.40 The yearly report counts corrective actions by the UTC year | FIXED ON MAIN (89ca6edc) | passes | wrong word or picture | `src/modules/qms/src/annual.rs:130` |

## Notes

### 5.1 One document over a blocking budget stops the whole posting run

Only a write that another run made first is stepped over; every other refusal ends the run, so the documents after it wait and the next night stops at the same place. The README says that a blocking budget refuses the entry, not the run. Documents before it are posted, and raising, archiving or changing the budget to a warning lets the run through, but no screen has those actions, only the action itself or an agent. The first line of a budget needs an action call too (5.9), so workspaces that use only the screens do not get here yet. Fixed by fix/budget-refusal-stops-posting (fork, not on main): it moves the refusal into the run's `refused` list and goes on, for the reversal too.

### 5.2 A claim settled from an advance can still be paid in full

`pay` checks only that the claim is `approved` (`claims.rs:871`) and never reads `expense_advance_use`; `may_pay` (`claims.rs:249`) is the same, so the Pay button stays after **Settle against an advance** (`surfaces/advances.toml:118`). A manager or the owner reaches it on the screens. XL pays nobody itself (the help says so), so what is wrong is the record and the 335 entry, and real money only where somebody pays because the screen still asks for it. Settling writes no entry to the books, so today Pay is also the only thing that clears 335: a fix has to say how a settled claim closes, not only hide the button.

### 5.3 A refused re-invoice leaves lines on the customer's order, and the retry writes them again

Fixed by 19f96911 (#459): all lines are prepared first, which refuses the missing VAT, and the lines, the record and the claim's link are then one transaction. The report's test passes with one change, `orders::get` takes the context now. The existing test `expense_lines_wait_for_the_claim_link` holds it.

### 5.4 An expense in lira is written on a euro order as the same number of euros

The rewrite of this path in 19f96911 still passes `unit_price: line.net` for the order's line, `confirmed_for_partner` answers no currency (`sales/src/published.rs:212`), and nothing compares the two. A manager reaches it with **Re-invoice to a customer** when the one open order is in another currency. The order line can still be corrected before it is invoiced, and the draft invoice path is not concerned.

### 5.5 The Pay form sends 102 for a claim paid by company card

The form's fixed default 102 is always sent, so the fallback to the card's account in `claims.rs:874` never runs from the screen. The report says that the card's account is never used from the screen; that is too strong, since the box is free text and the help tells the person to give the account it was paid from. It is a wrong default that a manager can type over, and the card's account is not shown beside it.

### 5.6 Two lines on one account in one entry are each checked alone against a blocking budget

`$own` is the current line alone and the stored sum leaves the whole entry out (`schema.surql:271`), although the comment above the event says "this entry's own matching lines added in". The entry form has one debit and one credit account, so a person meets it only with an entry of more lines sent through the action, or a posting profile that puts two lines on one account. What is lost is the block, not a figure: the entry itself is right.

### 5.7 A reversal uses up a cost centre's budget instead of giving it back

Portions are stored without a sign and both the event and `usage` (`budget.rs:219`) add them without the line's side, while the analytic report signs them, and the README says of it that a credit portion is negative, "so a reversal nets to zero". A new test shows the other half: income of 60 on a cost centre reads as minus 60, so such a budget never blocks. A budget without a cost centre is right. The journal itself is never wrong: under `block` the reversal is refused, under `warn` the screen shows the double. Fixed by fix/budget-reversal-gives-back (fork, not on main), in the event and in `usage`.

### 5.8 Budgets of two periods on one account each show the spending of both

The journal is read once from the earliest first day to the latest last day of all listed lines (`budget.rs:285`), and `usage` compares the account only, against the README's "over the line's days". The owner sees it on the budgets screen as soon as two budgets with different days watch one account. Only the screen is wrong: the event that blocks uses each budget's own days.

### 5.9 A new budget cannot be given its first line from the screen

The picker of the line form reads `accounting.budgets`, which lists budget lines (`budget.rs:276`), so a budget without a line is offered nowhere, and no other screen lists budgets. The walk over every form writes the first line itself for this reason (`src/apps/server/src/screen_walks/every_field.rs:105`). Every new budget is concerned, not only the first; an action call or an agent can add the line.

### 5.10 An order added to one already accrued is not accrued, and the answer is a success

`existing` matches when any one line was accrued before, and `post` then answers that old pair without looking at the other orders. The README says "A retry or overlapping run returns the existing pair", which covers a second run of the same selection and does not say that a new order is dropped, so it is not taken as intended. The accountant reaches it in the accrual wizard, whose list still offers orders already accrued (`src/apps/server/src/accrued.rs:302`). Accruing the new order on its own works, so it can be repaired once somebody notices.

### 5.11 One deferral in a closed month stops all the others

`recognize` returns at the first refused month, and its order is by start (`deferral.rs:174`), so an older schedule in a closed month stands before every newer one. An accountant reaches it with the button on the deferrals screen; nothing is written wrongly, and slices written before the refusal stay. The way round is to reopen the month with a reason, or an exception by the owner.

### 5.12 The profile change form does not offer 39 posting profiles

The list is typed by hand and 39 seeded profiles are not in it, among them `credit.price` and `debit.note`, for which the README tells the owner to "assign the same withholding account". The table shows them and there is no other form. `accounting.update_profile` takes them, so the action or an agent works.

### 5.13 A draft invoice from another company's claim is written in the current company

Fixed by 00978fc8 (#464): the draft goes through `draft_in_company` with the claim's company, and open orders are read in that company only (`reinvoice.rs:101`). The existing test `a_claim_is_re_invoiced_in_its_own_company` holds both.

### 5.14 Emptying VAT, note or re-invoice product says it saved and changes nothing

The web client sends `null` for an emptied box (`src/apps/web/src/components/detail.tsx`), and these fields read `null` as not mentioned, against rule 17 of `docs/module-contract.md`. The category's re-invoice product (`model.rs:45`), which the report only read, was run now and fails too. For the VAT code the stored VAT stays in the claim and is posted on approval; removing the line and writing it again works around it, and choosing another code works.

### 5.15 The 51st budget line is saved and answered with an error

The answer looks for the new line on the first page of 50, so a line that sorts after them ends in `action.bad_output` although it was saved. It takes more than 50 lines over all active budgets, which one budget with cost centres reaches. Nothing is lost; the list shows the line afterwards. A change of a line (`budget.rs:561`) has the same shape and, read only, so has any change of a line of an archived budget.

### 5.16 A receipt total of "1,250" is read as 1.25

The test beside it says "A thousands mark is not read as a point" but only tries text with both marks. It needs a model that answers text with a comma although it was told to give "a number with a point" (`receipts.rs:24`). The line is marked **Read from the receipt** and the help tells the person to check it. Low.

### 5.17 The cost centre search does not find names whose non-English letters differ in case

This is the one search in these modules that lowers ASCII letters only; every other one uses `fold_key`. The plan picker uses the same function (`actions/defs_analytic.rs:19`). Typing the letter as it is stored, or the code, finds it.

### 5.18 A hand entry on a customer's or supplier's account cannot name them

The form has no partner field, although `SimpleEntry`, described as an entry "as a screen writes one", has one (`model.rs:282`). The partner statement counts only lines that name the partner (`statements.rs:700`), so the account and the statements stop agreeing. The journal's totals stay right, and the action takes a partner, so the way round is the action or an agent.

### 5.19 Screens show a record id where a name or code is meant

The rows are still built from `record::id(...)` (`accounting/src/analytic.rs:297`, `expense/src/claims.rs:59`) and the columns have no format that turns them into names (`expense/surfaces/claim.toml:230` and `:233`). A draft claim's details do not show its card at all.

### 5.20 A receipt cannot be added to an expense line that exists

`expense.update_line` takes a `file` (`model.rs:367`) and the line's screen shows the receipt's name without an edit. It is a missing control, not a wrong result: while the claim is a draft the line can be taken off and written again with its receipt.

### 5.21 The unit list shows a stored code for what a unit measures

The column has no `enum_prefix`, the unit's own screen has one (`surfaces/unit.toml:39`), and the words exist in every language file.

### 5.22 Cancelling an order while a run is open locks its work centre for good

Completing asks for an open run (`completing.rs:90`), cancelling does not, and a cancelled order may not be written again (`schema.surql`, `mfg_order_done_is_final`), so `stop` (`floor.rs:431`) is refused and `open_run` stays set. The Cancel button is on the screen for an order in progress and needs `manufacturing.admin`. No action frees the centre; the way round is a new centre with another code, which existing bills do not name.

### 5.23 Finishing an order with a long team name moves the goods and leaves the order stuck

The team's length is checked only by the schema (200 characters), in the last write, after the goods have moved, and no action takes an order out of `completing`. The Complete form has the box (`surfaces/order.toml`, `id = "team"`), so it can be reached, but only with more than 200 characters in a team name, which is rare. The goods and parts are moved correctly; the order's end and the books entry for the operations are missing. The same hole is open to any other failure of that last write, which matters more.

### 5.24 The steps of a batch record cannot be recorded or verified from the screen

Fixed by 4eee5ecb (#454): both numbers are read with `wire::whole`, and the two forms now offer the steps that can be recorded or verified.

### 5.25 A work centre is looked up by its code alone, so another company's centre is used

All three tests still fail: the cost of an order (`confirming.rs:90`), the centre of a step added by code (`work_centres.rs:63`; the form sends the code, `surfaces/bill.toml:135`) and the OEE screen, which counts one run on both centres (`floor.rs:779`). 00978fc8 made the goods and the books follow the order's company but left these. It needs one person working in two companies that use the same centre code. Which centre wins in the cost depends on the order of a map, so it can also come out right. The load screen's sum (`ordering.rs:238`) was only read.

### 5.26 A calibration certificate is recorded on another company's instrument with the same code

`by_code` in `equipment/src/published.rs:67` takes the first match among all companies of the person, and the form sends only the code (`surfaces/record_form.toml:25`). A code is unique per company only, so two instruments may share it. The certificate lands on the other instrument, a reading is fixed once written (`calibration/schema.surql:152`), and the right instrument stays overdue. It needs one person who works in both companies and a shared code.

### 5.27 A batch's tree and taking an order apart mix two companies' orders of the same number

Half of it is fixed: 00978fc8 (#464) asks stock with a handle of the order's own company when an order is taken apart (`unbuilding.rs:25`), and a test for that alone passes now. The tree still asks by the number in all companies of the reader, and lists the other company's batch as a component. It needs a reader of both companies, two orders of the same number, and batches; what is left is a wrong picture on the batch's screen, which matters most in a recall.

### 5.28 One product with two active bills stops planning for every product

The loop over all products passes the refusal of `bill_of` on, so the planning screen shows an error instead of its list, without naming the product. That two active bills are refused where one must be chosen is pinned (`tests/kits.rs`, `two_active_bills_for_one_product_are_refused`), but that test is about confirming one order, not about planning. Anybody who may add a bill can cause it from the screen; switching one bill off cures it. Fixed by fix/planning-two-active-bills (fork, not on main).

### 5.29 A sale of a kit ignores how many kits the bill yields

`remember_kit` hands stock `part.qty` as it stands on the bill, while an order divides by `yields` (`confirming.rs:195`) and the README says a sale reserves and ships the kit's components. The scrap percentage is left out in the same line (read only). It needs a phantom bill that yields more than one, and no screen sets the kind of a bill (`surfaces/bills.toml`, `surfaces/bill.toml`), so it is met only through the action or an agent.

### 5.30 A bill that does not divide evenly asks for a hair more than there is

The quantity is divided by the yield first and multiplied after, with no rounding, and the copy on the order is frozen. It bites only where the division does not end (a yield of 3, 6, 7 and so on) and the shelf holds exactly what is needed; with anything more on the shelf the order completes and stock keeps a remainder with many decimals. `drafts.rs` works out the availability in the same way.

### 5.31 Scrap typed without a reason is dropped without a word

The count is kept only when a reason comes with it, and the form checks neither (`surfaces/floor.toml:86`). Anybody who stops a run reaches it. The help says to give what was scrapped with **Why scrapped**, but not that a count alone is thrown away. The order's scrap can still be typed when it is completed, so the finished quantity need not be wrong; the run, OEE and the causes list stay wrong.

### 5.32 Merging two drafts asks for a number and wants an id

Fixed by 4eee5ecb (#454): the box is now a picker of the drafts that fit, which shows the number and sends the id. The report's own test still fails, because it sends the number to the function; that is no longer what the form does, so it does not test the claim any more. The existing test `merge_and_floor_offer_only_matching_orders_on_both_pages` was run now, passes, and holds the picker.

### 5.33 Planning proposes to make a kit that can never be confirmed

`bill_of` does not read the kind of the bill, and confirming refuses a phantom one. As in 5.29, no screen makes a phantom bill, so it is met only where one came through the action. The draft can be cancelled, after which the same suggestion comes back; setting the product to be bought stops it.

### 5.34 Bill 501 is not seen by the supply of a sale or by the subcontracting picker

`active_bills` still ends at 500 by name. After 00978fc8 the port reads the seller's company only (`src/apps/server/src/fulfil_port.rs:126`), so the limit is 500 bills of one company, and it still uses this list although `active_bills_of` exists. The sale is confirmed and no order to make is opened. The test covers the published function; the two callers were read. It needs more than 500 active bills.

### 5.35 A serial typed in small letters loses its warranty

`a_unit` accepts the code whatever its case and keeps it as typed, while `delivered_on` (`stock/src/published/trace.rs:88`) and the serial's own screen (`orders.rs:309`) compare it exactly. The serial is a text box on the new repair form (`surfaces/orders.toml:48`), so anybody who opens a repair can meet it. Lines then start as charged; the person can still set each one to not charged, so the customer pays only if nobody sees that the warranty is missing.

### 5.36 A product received for repair cannot be given back once the repair is cancelled

19f96911 rewrote receiving and returning and kept `not_cancelled` before the return, and cancelling does not look at a received unit. The existing test pins that a cancelled repair refuses a quote, not this. Receive and return have no button on any screen, so only an action call or an agent reaches it; a stock move by hand can take the unit off the shelf.

### 5.37 A repair opened without a customer can never get one

The customer is optional on the form, `OrderChange` refuses a `partner`, and no statement writes it later, yet the refusals say "Name the customer before invoicing." (`orders.rs:864`). It is reached on the screen. The way round is an invoice by hand in the invoice module, or cancelling the repair before it is finished and opening it again.

### 5.38 Receiving a unit twice at the same moment puts two in stock

Fixed by 19f96911 (#459): the stock move and the mark are one transaction that is refused when the unit was already received, and giving back is written the same way. The existing test `two_people_record_the_same_trip_once` tries both.

### 5.39 A planning suggestion pressed twice at once makes two orders

Only two calls in the same moment do it: once the first draft is there, a second press is answered with nothing suggested, as the README says. What comes out is a second draft order, visible in the list and easy to cancel; nothing is made or moved. The report's description is right, its weight is low. A race only.

### 5.40 The yearly report counts corrective actions by the UTC year

Fixed by 89ca6edc (#461): the count now runs from the start of the year to the start of the next in the workspace's own zone. The existing test `late_documents_count_capas_in_the_workspace_year` holds it.

### 5.41 A work centre's minutes a day cannot be emptied

The box is on the centre's card (`surfaces/centre.toml:28`) and an emptied one sends `null`, which `$minutes ?? minutes_a_day` keeps as it was, against rule 17 of the module contract; the platform has `mentioned_whole` for this. The limit only matters where a day is planned: it moves an operation to its alternative centre and marks days as over. A very large number is a way round.

### 5.42 The floor, OEE and causes screens stop at 200 work centres, inactive ones counted

All three read one page of 200 centres and drop the inactive ones afterwards (`floor.rs:614`, `:765`, `:834`). The floor list was run, the other two were read. Few plants have so many centres, and a centre's own screen still opens.

### 5.43 Labour on a repair or a service job takes the VAT code as free text

The part form beside it is a picker over `tax.for_sale`; the labour form is a text box filled with `KDV20`, in `service/surfaces/job.toml:245` too. `KDV20` is seeded in every workspace and an unknown code is refused, so it is an inconvenience, not a block, unless that code was put away.

## Shared causes

- **A code or number looked up in all companies of the reader** (5.25, 5.26, 5.27): codes and order numbers are one per company, and the lookup takes the first match among all of them. 00978fc8 cured this for goods, books and unbuilding; centres, instruments and the batch tree are left.
- **The budget's two sums** (5.6, 5.7, 5.8): what the event counts and what the screen counts are written twice, and each leaves something out: the entry's other lines, the side of a portion, the line's days.
- **One refusal ends a loop over many** (5.1, 5.11, 5.28): each returns the first error instead of collecting it and going on.
- **A phantom bill read as a normal one** (5.29, 5.33): the kind or the yield is not looked at. Neither can be made on a screen yet.
- **An emptied box that keeps its value** (5.14, 5.41): the field is not read with the platform's `mentioned` helpers.
- **A page used as if it were everything** (5.15, 5.34, 5.42): the first 50, 500 and 200 rows.
- **The form lacks what its action takes** (5.5, 5.9, 5.12, 5.18, 5.20, 5.43), and 5.37 where the action lacks it too.

## What the report exaggerated

- 5.1: the run stops until somebody changes the budget, not for good; and a budget gets its first line only through an action today.
- 5.2: XL sends no money; a second record of payment is what is possible, and today it is also the only way to close 335.
- 5.5: "the card's account is never used from the screen": it can be typed.
- 5.6: not reachable with the entry form, only with an entry of more lines.
- 5.23: needs a team name of more than 200 characters.
- 5.29, 5.33: no screen makes a phantom bill.
- 5.30: only where the division does not end and the shelf holds exactly the need.
- 5.36: receive and return have no button.
- 5.39: a race that leaves one extra draft, which can be cancelled.
- 5.43: `KDV20` is seeded everywhere, so the refusal is rare.

## Not in this table

Nothing.

## Not checked

- Read only, no test: 5.18, 5.19, 5.20, 5.21, 5.43, and these parts: the load screen in 5.25, the scrap percentage in 5.29, the two callers in 5.34, the OEE and causes screens in 5.42.
- No screen was opened in a browser, and nothing was tried on a server; screens were judged from their files and the web client's source.
- The fork's three branches named above were read, not built.
- The findings the report itself dropped were not looked at again.
