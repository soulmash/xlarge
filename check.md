# Check of modules 7

Checked against upstream main 00978fc8. 34 findings are still wrong, 2 are fixed on main (both by #464), 1 is unclear and none turned out to be intended. 41 tests were run now for 36 of the 37 findings: 39 still fail at the claimed place and 2 pass. The one finding without a test (7.37) was read.

Main moved to 3b42bcb6 (#465, payments on iyzico's page) while this was written. It touches none of these modules, so nothing was run again for it.

| Finding | Verdict | Test run now | Weight | Place |
|---|---|---|---|---|
| 7.21 Overtime is paid at nought where no hourly cost was typed | STILL WRONG | fails | money, stock or books wrong | `src/modules/payroll/src/runs.rs:643` |
| 7.20 Somebody who left inside the month is paid the whole month | STILL WRONG | fails | money, stock or books wrong | `src/modules/payroll/src/runs.rs:380` |
| 7.2 An order made from a request takes a foreign price as local money | STILL WRONG | fails | money, stock or books wrong | `src/modules/purchase/src/orders/report.rs:28` |
| 7.3 Changing the quantity of a line drops the variant's extra price | STILL WRONG | fails | money, stock or books wrong | `src/modules/purchase/src/orders/lines.rs:219` |
| 7.10 An order moved to another supplier still uses up the first supplier's blanket | STILL WRONG | fails | money, stock or books wrong | `src/modules/purchase/src/orders/changes.rs:303` |
| 7.4 What is on its way of a product counts tonnes as kilograms | STILL WRONG | fails | money, stock or books wrong | `src/modules/purchase/src/published.rs:24` |
| 7.5 A dropship order counts as goods on their way for ever | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/purchase/src/published.rs:27` |
| 7.22 A meal card written after the first working pays no meals | STILL WRONG | fails | money, stock or books wrong | `src/modules/payroll/src/runs.rs:621` |
| 7.23 A bonus typed on a payslip with overtime is swallowed | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/payroll/src/runs.rs:637` |
| 7.19 A supplier's file in euros is entered in lira | STILL WRONG | fails | money, stock or books wrong | `src/modules/edocument/src/actions.rs:207` |
| 7.25 The despatch advice writes grams, tonnes and square metres as pieces | STILL WRONG | fails | money, stock or books wrong | `src/modules/edocument/src/despatch.rs:858` |
| 7.1 A service job's invoice is written in the company the person works in | FIXED ON MAIN (00978fc8) | passes | money, stock or books wrong | `src/modules/service/src/jobs.rs:558` |
| 7.8 A dropship order is bought by the company the person works in | FIXED ON MAIN (00978fc8) | adapted, passes | money, stock or books wrong | `src/apps/server/src/fulfil_port.rs:106` |
| 7.24 Overtime turned into leave replaces what was turned before, and is paid as well | STILL WRONG | fails | data lost | `src/modules/attendance/src/overtime.rs:564` |
| 7.18 A real Peppol invoice never becomes a draft, and nothing says so | STILL WRONG | fails | work blocked | `src/modules/edocument/src/peppol.rs:552` |
| 7.9 A purchase order changed after it was e-mailed is never sent again | STILL WRONG | adapted, fails | work blocked | `src/modules/purchase/src/mailing.rs:167` |
| 7.7 Throwing the invoice draft of a service job away leaves the job impossible to invoice | STILL WRONG | fails | work blocked | `src/modules/service/src/hooks.rs:29` |
| 7.6 A service job stopped in the middle of completing has no button that finishes it | STILL WRONG | fails | work blocked | `src/modules/service/src/jobs.rs:187` |
| 7.11 After signing up on the site a customer is shown a link that cannot be followed | STILL WRONG | fails | work blocked | `src/modules/customer_portal/src/account.rs:247` |
| 7.14 The customer's quote does not say which lines are optional and offers no way to add one | STILL WRONG | fails | work blocked | `src/modules/customer_portal/surfaces/quote.toml:84` |
| 7.15 Blankets and requests for quotation cannot be made in another currency on the screen | STILL WRONG | fails | work blocked | `src/modules/purchase/surfaces/rfqs.toml:26` |
| 7.34 An objective's owner and title cannot be changed on its screen | STILL WRONG | new, fails | work blocked | `src/modules/okr/surfaces/objective.toml:123` |
| 7.26 Two suppliers with the same invoice number share one Peppol draft | STILL WRONG | fails | work blocked | `src/modules/edocument/src/peppol.rs:481` |
| 7.32 A work centre closed on a day still has its minutes that day | STILL WRONG | fails | work blocked | `src/modules/attendance/src/published.rs:139` |
| 7.12 The history of an order, an invoice and a portal link names the wrong record | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/purchase/src/actions/subjects.rs:111` |
| 7.13 A request for quotation is sent to suppliers without a unit | STILL WRONG | fails | wrong word or picture | `src/modules/purchase/src/rfqs.rs:319` |
| 7.27 The week's clock lines stop at 300, and three more attendance lists stop without a word | STILL WRONG | fails | wrong word or picture | `src/modules/attendance/src/clock.rs:422` |
| 7.29 The clock's week counts a forgotten clock-out for days | STILL WRONG | fails | wrong word or picture | `src/modules/attendance/src/clock.rs:197` |
| 7.28 Annual leave granted by its type is not in the person's balance | STILL WRONG | fails | wrong word or picture | `src/modules/attendance/src/leave_types.rs:191` |
| 7.30 A name with a dotted capital I is not found among leave requests | STILL WRONG | fails | wrong word or picture | `src/modules/attendance/src/leave.rs:671` |
| 7.35 An objective's period is searched in the letters it was typed in | STILL WRONG | fails | wrong word or picture | `src/modules/okr/src/goals.rs:157` |
| 7.33 Reading the Peppol answers again writes them again | STILL WRONG | fails | wrong word or picture | `src/modules/edocument/src/network.rs:542` |
| 7.17 The search on service jobs does not find a customer | STILL WRONG | new, fails | wrong word or picture | `src/modules/service/src/jobs.rs:229` |
| 7.31 Who is absent ignores the workspace's calendar | STILL WRONG | fails | wrong word or picture | `src/modules/attendance/src/whereabouts.rs:211` |
| 7.36 A leave type switched off can still be asked for | STILL WRONG | fails | wrong word or picture | `src/modules/attendance/src/leave.rs:324` |
| 7.16 Two lines of an order can share one position | STILL WRONG | fails | wrong word or picture | `src/modules/purchase/src/orders/lines.rs:93` |
| 7.37 "Needs a document" on a leave type does nothing | UNCLEAR | none (read only) | wrong word or picture | `src/modules/attendance/src/leave_types.rs:134` |

## Notes

### 7.1 A service job's invoice is written in the company the person works in

Fixed by 00978fc8 (#464): `invoice` now calls `draft_in_company` with the job's company (jobs.rs:558), the README says so, and main has its own test for it (`a_job_s_invoice_and_people_are_its_own_company_s`). The report's test, unchanged, passes.

### 7.2 An order made from a request takes a foreign price as local money

`last_price` reads only `unit_price` and the order's date (report.rs:28), and `requests::order` (requests.rs:394) puts that number on an order that is always in the workspace's currency. The help says the line is "priced at what the product was last bought for" (help/request.en.md:22) and names no currency, so 3 dollars becoming 3 lira is not what is written. Anybody who presses **Write as a purchase order** on an approved request reaches it, when the last purchase was in another currency and the supplier has no list price or blanket. The half about the unit, which the report only read, is now shown by a new test: 1000 a tonne becomes 1000 a kilogram. The result is a draft that a person can still correct.

### 7.3 Changing the quantity of a line drops the variant's extra price

`update_line` prices the line again from the supplier's list (lines.rs:219-231) and never reads the variant, while `add_line` adds the extra (lines.rs:81) and the README says the price is "the supplier's price plus the variant's extra" (README.md:17). It is reached from the order line's own screen, where quantity and price are edited in place. It needs a variant with an extra and a supplier's list price. Any edit of such a line does it, also one of the expected day or the discount. Fixed by fix/purchase-line-variant-price (fork, not on main).

### 7.4 What is on its way of a product counts tonnes as kilograms

The sums at published.rs:24-32 take `qty` as typed and never look at the line's `unit`. Purchase planning adds the answer to the stock on hand, which is in the product's unit (manufacturing/src/planning.rs:203-207), and the recall pack prints it as a bare number (recall/src/packs.rs:320). Any order line in another unit than the product's reaches it from the ordinary screens. What is wrong is a suggestion and a figure: nothing is bought until a person presses the suggestion.

### 7.5 A dropship order counts as goods on their way for ever

The query at published.rs:27-30 has no condition on `dropship`, and receiving a dropship is refused (orders/receiving.rs:43), so nothing ever takes the quantity away. The README says such an order "is not received onto a shelf" (README.md:33). It is reached by every confirmed sale line marked dropship of a product that is also planned with a reorder point. "For ever" holds unless the order is cancelled. The harm is that planning suggests too little. The test calls the function that a confirmed sale calls through the server.

### 7.6 A service job stopped in the middle of completing has no button that finishes it

`can_complete` asks for `in_progress` alone (jobs.rs:187), and the screen's Complete, Cancel and all other forms hang on it or on `open`, which is false in `completing`. The README promises that "a stopped call resumes" and `complete` does resume (completion.rs:204), but only a caller of the action can ask for it. It is met only after a server stop, a lost database answer or a failed put-back in the middle of completing, so it is rare. Then the parts are off the shelf and the job cannot be invoiced from the screens. The test sets the state directly, as main's own resume tests do.

### 7.7 Throwing the invoice draft of a service job away leaves the job impossible to invoice

Service has no hook on `invoice.delete_draft` (hooks.rs:29) while project has one that frees its hours (project/src/hooks.rs:28), and the schema refuses to clear a set invoice (schema.surql:75). The README and the schema say that a done job takes "the invoice it is given once", but that is about a second invoice, not about one that no longer exists; the invoice help says of a thrown-away draft that "its order can then be invoiced again". It is reached from two ordinary screens. The money is not lost if somebody types the invoice by hand, but the job names a missing invoice for good.

### 7.8 A dropship order is bought by the company the person works in

Fixed by 00978fc8 (#464): `raise_dropship` takes a company, and the server looks up the one that sold the goods (`seller`, fulfil_port.rs:72 and :106). The report's test was adapted to the new argument and passes. The way through the server is covered by main's own test `a_sale_is_fulfilled_by_the_company_that_sold_it`, which I read and did not run.

### 7.9 A purchase order changed after it was e-mailed is never sent again

`hand` answers with the old mark for the same kind, document and address (mailing.rs:167), and the unique index holds no version (schema.surql:710). The README's rule is "The same document to the same address is queued once"; its tests send an unchanged order twice, so an order approved again at another quantity is not covered by what was meant. **E-mail the order** stays on the screen after the change and answers as if it was sent. A person who knows can download the PDF and send it from their own mail. The same holds for a request for quotation, but its lines are fixed once it is open, so nothing changes there.

### 7.10 An order moved to another supplier still uses up the first supplier's blanket

`update` changes the partner and the currency and only asks for a new approval (changes.rs:303, :325); it neither gives the draw back nor prices the lines again. The README names "another supplier" among what a blanket is not used for, and says the quantity comes back when the line or the order goes (README.md:63-66). The supplier is edited in place on the order's screen (surfaces/order.toml:104). The first agreement shows less left than there is, and the second supplier is asked for the first one's price. A person can cancel the order to get the quantity back. The currency case was read, not run.

### 7.11 After signing up on the site a customer is shown a link that cannot be followed

The page prints `/#portal=...` as plain text in a paragraph (account.rs:247-253), with no host and no `href`, and the caller passes the stored text as it is (apps/server/src/site/account.rs:141). The README says that answering the mail "shows the portal link once; it opens the same way a link the laboratory issued does", which it does not. Every customer who signs up on the site reaches it. "Cannot be followed" is a little strong: somebody who types the text after the site's name gets in, and staff can issue a new link.

### 7.12 The history of an order, an invoice and a portal link names the wrong record

The id is looked for in the answer first (platform/src/registry/defs.rs:203), and these writes answer with another record: `enter_invoice` with the invoice, `record_payment` with the payment, `send_order` and `send_rfq` with the mail's mark, `add_blanket_line` with the line (subjects.rs:111, 126, 31, 36, 46). Entering an invoice and recording a payment, and both cases of the portal link, are shown by tests; the others were read. Nothing is lost: the entry is in the chain with its whole input, but it is missing from the history on the order's or invoice's own screen. For the portal see customer_portal/src/actions.rs:401.

### 7.13 A request for quotation is sent to suppliers without a unit

The first product's unit is stored as typed (rfqs.rs:319) and the form has no unit field, while a further line falls back to the product's unit (rfqs.rs:432). The PDF has a unit column, which stays empty for that line (mailing.rs:267). Every request made on the screen has it. Seen beside it and not in the report: the PDF of the purchase order itself has no unit column at all (`order_page`, mailing.rs:235), though each order line has a unit, so 2 tonnes are printed as 2.

### 7.14 The customer's quote does not say which lines are optional and offers no way to add one

The table at quote.toml:84 has position, description, quantity, unit price and net, and the form has the decision and the code. The write takes `add` (src/quotes.rs:49) and the answer already carries `optional` and `included` for each line, so only the screen is missing. The sales help says an optional line stays out of the total "until you or the customer add it" (sales/help/quote.en.md:22). Every customer with an optional line on a quote meets it; staff can add the line for them.

### 7.15 Blankets and requests for quotation cannot be made in another currency on the screen

The forms at rfqs.toml:26 and blankets.toml:24 have no currency field, and both writes take one; the README says a blanket order is "a period, a supplier and a currency" (README.md:57). No screen changes it afterwards. Only the API can make one in euros. It is a missing field and no wrong figure: the forms do not claim another currency.

### 7.16 Two lines of an order can share one position

The next position is the count plus one (lines.rs:93), so a line added after one was taken off repeats the last number. `purchase.remove_line` is on no screen, as the report says, so only the API or the assistant gets there. The lines are read `ORDER BY position` (orders.rs:262), so two of them may change places on the screen and the PDF. No amount changes.

### 7.17 The search on service jobs does not find a customer

The condition at jobs.rs:228-231 has the code and the description. The table shows the customer's name first after the code, and the lists beside it (sales orders, purchase orders, deliveries, inspection visits, help desk) all search the partner's name, so this one is the exception and no text says it is meant. A new test plans a job for a customer and searches the name. It is a gap: the search answers what it was written for.

### 7.18 A real Peppol invoice never becomes a draft, and nothing says so

`tag` looks for `<name>` with no attribute (peppol.rs:552), and `draft` refuses a file whose `TaxExclusiveAmount` it did not find. BIS Billing 3.0 requires `currencyID` on every amount, so every real file is refused, and `receive_from` turns any error into no draft (network.rs:337). The row says **Received**, `draft` is on no column of the screen, and the row does not keep the file's text. Only a workspace whose server has a Peppol key reaches it, by **Receive from Peppol**. The report did not quote its helpers, so the access point and the BIS file of the test were written again here, and the result is the same.

### 7.19 A supplier's file in euros is entered in lira

`confirm` hands purchase the two amounts and drops the draft's currency (actions.rs:207-215), and `enter_supplier_invoice` says its amounts are "in the order's currency" (purchase/src/published.rs:209). Nothing compares the two. No screen confirms a file: the help says "You cannot import or confirm a supplier file here yet", so only the action, by the API or the assistant, reaches it. When it does, the payable is wrong by the whole exchange rate.

### 7.20 Somebody who left inside the month is paid the whole month

`month_spans` (runs.rs:357) cuts a month only where pay cards begin, and a pay card has no last day; the contracts read in the same function set the wage and the last week's overtime, never the days. The help tells the person to enter the leaver's last contract day before working payroll out, and says nothing of the days, so the full month comes without a warning. A comment in tests/exemption.rs:125 ("August, whose ten days a run does not know") shows the gap is known, but no text of the product says it, so it is not counted as intended. It is reached from the payroll screens for every leaver who is not archived. The figure stands on the payslip before the run is reviewed, but the line lets only the extra and the meal days be changed.

### 7.21 Overtime is paid at nought where no hourly cost was typed

Hours with no rate become `Decimal::ZERO` (runs.rs:643-653) and neither the line nor the run says so. The employees README does say that the hourly cost is typed by hand and that "nothing derives it from a contract or a pay card" (README.md:36-41), so that part is meant; the silence is not written anywhere. `employees.set_hour_cost` is on no screen, so a workspace that uses only screens reaches this for everybody with overtime. The hours do stand on the payslip beside 0.00, so an attentive person can see it and type the money by hand.

### 7.22 A meal card written after the first working pays no meals

The line kept from the first working wins over the count (runs.rs:618-627), and it does not record whether its days were typed or counted. A counted nought is then kept as if somebody had typed it. It is reached from the screens: work out, add a pay card with meals from the first of the month, work out again. The payslip shows nought meal days, and **Change** can set them, so it is wrong only while nobody notices.

### 7.23 A bonus typed on a payslip with overtime is swallowed

The code's comment says the typed figure is the whole extra with the overtime in it (runs.rs:628-632), so the report's own test, which wants 550, asks for a reading the code does not mean. The adapted test follows the code's reading: 500 typed gives 500, but 100 typed beside 450 of overtime is taken without a word and dropped (runs.rs:637-639). The box **Paid beside the wage** does not say that the overtime is in it. It is reached from the payslip's **Change**. Fixed by fix/payslip-bonus-with-overtime (fork, not on main), which refuses an amount below the overtime.

### 7.24 Overtime turned into leave replaces what was turned before, and is paid as well

The write is an UPSERT that sets the hours of the one compensatory row a year (overtime.rs:564-567), so the second range wipes the first. The statutory grant beside it adds, and the README says for that one "never replaced". The second half, that payroll also pays the hours, is a decision and not a plain error: the README of attendance says of work rows that payroll does not read them, and nothing says it for turned hours. Both are shown by a test. The action `attendance.turn_overtime_into_leave` is on no screen, so only the API or the assistant reaches it, and the allocation is a figure shown in a table: no request is checked against it.

### 7.25 The despatch advice writes grams, tonnes and square metres as pieces

`unit_code` knows KG, L and M and writes everything else as `C62` (despatch.rs:858-864), while the invoice's list has nine more names (invoice/src/ubl.rs:61). It is reached from **Write the e-despatch** for any delivery in such a unit, and the file is kept as first written. No stock and no booking is touched: what is wrong is the quantity in an official document that the person then sends through a provider.

### 7.26 Two suppliers with the same invoice number share one Peppol draft

With no `cbc:UUID` the draft's key is the bare invoice number (peppol.rs:478-481), and the index is on company and uuid (schema.surql:75). The second supplier's document is then tied to the first one's draft (network.rs:336). Today nobody can meet it with a real file, because 7.18 refuses the file earlier; the test has to take the attributes out. It becomes real on the day 7.18 is repaired, so the two belong in one fix.

### 7.27 The week's clock lines stop at 300, and three more attendance lists stop without a word

The limits are 300 lines (clock.rs:422), 200 requests (leave.rs:672), 200 kiosk lines (kiosk.rs:160) and 50 handovers (roster.rs:203), and `page` always answers `next: null` (actions.rs:46). No help text names them. The clock lines and the handovers are shown by tests; the requests and the kiosk were read. A manager of some sixteen people or more reaches the first within a week. Everything is still stored, and searching a person's address on the lines or requests finds the older rows; only the handovers cannot be searched past the limit.

### 7.28 Annual leave granted by its type is not in the person's balance

`allocate` writes only `leave_allocation` (leave_types.rs:221) and the balance reads `leave_balance` (leave.rs:698). The help does say to use **Grant leave days** for annual leave (help/about.en.md, step 3), so the right way is written, but the picker of the other form offers annual leave and its own article says nothing. A manager reaches it from the screen. No request is refused for want of balance, so what is wrong is the figure on **My leave**. Whether to write both or to leave annual leave out of that picker is a choice for the fix.

### 7.29 The clock's week counts a forgotten clock-out for days

`week_minutes` is the whole span of the lines (clock.rs:197), while the README says that overtime and the clock "read the same lines by the same rules" and that a clock-out pressed days later does not stretch the shift. Anybody who forgets to clock out and presses it later sees it on **My clock**. Overtime and pay use the other function and are right.

### 7.30 A name with a dotted capital I is not found among leave requests

The query is folded with Rust's `to_lowercase` (leave.rs:681) and the column with `string::lowercase` (leave.rs:670-671); docs/module-contract.md:235 says to fold with `fn::fold_key`, never in Rust. A manager who types the name in plain letters on **Leave** misses the person; typing the address finds them. The clock lines search only the address (clock.rs:421), where such a letter hardly ever stands, so that half of the report has no practical effect.

### 7.31 Who is absent ignores the workspace's calendar

`presence` reads the settings' weekdays (whereabouts.rs:211), while `published::working_days` asks the workspace's calendar first (published.rs:18). The help says absence counts "only on a working day". It shows only in a workspace with a resource calendar other than its settings, and that is written by `attendance.save_calendar`, which no screen offers. The board then says nobody is absent, or somebody is, on the wrong day.

### 7.32 A work centre closed on a day still has its minutes that day

`centre_minutes` is given a date and uses only its weekday (published.rs:139). The comment on `minutes_of_weekday` says that leave is not in that figure because "leave is a date, not a weekday", which explains the helper and not the door, whose own comment promises the minutes planned "on `day`". Manufacturing uses it for a centre's capacity (making/ordering.rs:160): the load screen shows minutes that are not there, and an operation is not given to its alternative centre (making/confirming.rs). Nothing is refused or lost, and a person who knows of the closure can plan another day. A resource calendar and its leave are written by actions that no screen offers, so few workspaces can have one.

### 7.33 Reading the Peppol answers again writes them again

`receive_responses` writes a row for each message on every press (network.rs:542-562), and no unique index stops it. The table of answers has no document column (surfaces/peppol.toml), and only `respond` moves a document's state. Only a workspace with a Peppol key reaches it. The rows are extra lines in a list; no document and no amount changes.

### 7.34 An objective's owner and title cannot be changed on its screen

The rows at objective.toml:123-125 have an editor for the period and the description and none for the owner, and the title is only the heading. `okr.update` takes both, and the README speaks of "changing an objective's words, period or owner". No other screen sends `okr.update`. A new test reads the screen's file and fails. Archiving the objective and writing a new one is the way round it, and loses the values.

### 7.35 An objective's period is searched in the letters it was typed in

A written period is stored in capitals and the filter compares what was typed as it is (goals.rs:155-159). Typing `2026-q4` in the list's box finds nothing, `2026-Q4` and `2026` find it. It is reached from the list's own filter and is over as soon as the person types the capital.

### 7.36 A leave type switched off can still be asked for

`ask` reads the inactive types too (leave.rs:324, `types(.., true)`) and never looks at `active`. The help says that a type cannot be switched off on the screen, so only the API makes one inactive, and ordinary staff then do not see it in the picker. A manager still sees and can choose it. What comes of it is a request that a manager has to approve anyway.

### 7.37 "Needs a document" on a leave type does nothing

The flag is stored and handed back and nothing else reads it (leave_types.rs:31, :134, model.rs:389). The help names the box and does not say what it does, so nothing written is broken. A person has to decide what it is for: a mark that a manager sees at the approval, a file asked for with the request, or a refusal without one. Until then the box is on the screen and has no effect.

## Shared causes

- **A number without its unit or currency**: 7.2, 7.4, 7.13 and 7.19 each pass a price, a quantity or an amount on and drop what it is counted in. The missing unit column on the purchase order's PDF (noted at 7.13) is the same.
- **An order changed after something hung on it**: 7.3 (the variant's extra), 7.9 (the mail's mark) and 7.10 (the blanket's draw) are all steps that `add_line` or the first approval does and that a later change does not do again.
- **Orders counted for planning**: 7.4 and 7.5 are the same query in `published::on_order` and belong in one fix.
- **A field the write takes and the screen does not offer**: 7.13 (partly), 7.14, 7.15, 7.34; and 7.21, where the hourly cost has no screen at all.
- **The payslip line does not say what was typed**: 7.22 (typed or counted days) and 7.23 (typed extra or overtime inside it).
- **The Peppol reader**: 7.18 hides 7.26. Repairing the first makes the second real.
- **Two readers of one rule in attendance**: 7.29 (clock and overtime), 7.31 (settings and calendar), 7.32 (weekday and date) and 7.28 (allocation and balance) each keep a second way of working out the same thing.
- **A search that leaves out or folds differently**: 7.17, 7.30 and 7.35.

## What the report exaggerated

- 7.23: the test wants the typed amount added to the overtime. The code says the typed amount includes it. What is wrong is only that a smaller amount is dropped without a word.
- 7.24: reached by the API or the assistant only, and the overwritten figure is one that no request is checked against. That payroll pays the hours too is a decision, not an error of the code.
- 7.26: cannot be met today with a real file, because 7.18 refuses it first.
- 7.19, 7.16, 7.31, 7.32 and 7.36 need an action that no screen offers. The report says so for most of them, but still gives four of them a high confidence.
- 7.6: only after a stop in the middle of completing.
- 7.11: the link does work for somebody who types it after the site's own address.
- 7.12: nothing is missing from the log itself, only from the record's own history.
- 7.27: the rows are kept, and in two of the four lists a search by person finds them.
- 7.30: the half about the clock lines concerns addresses only and has no practical effect.
- 7.4 and 7.5: a wrong suggestion, which nobody has to follow. No order is made by itself.

## Not in this table

None.

## Not checked

- Visitors: the report has no finding for it, so nothing was read there.
- Main's own test for 7.8 through the server was read, not run. The other tests of the eight modules were not run.
- Nothing was opened in a browser. What a screen offers was read from the surface files.
- Only read, not run: the currency half of 7.10; the writes of 7.12 other than entering an invoice, recording a payment and issuing a portal link; the request and kiosk limits of 7.27; the unmoved state in 7.33; the load screen and the alternative centre in 7.32; the way from planning to `on_order` in 7.4 and 7.5.
- The German and Turkish help was not read, and the payroll figures were not held against the law.
- The two fork fixes named here (7.3, 7.23) were judged by their diff or commit text; their own tests were not run.
