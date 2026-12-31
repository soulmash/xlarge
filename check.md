# Check of modules 2

Checked against main at 00978fc8, eight commits after the report. Of its 44 findings: 37 still wrong, 3 fixed on main, 0 intended, 4 for a person to decide. Tests were run now for 44 of the 44 findings: 41 still fail, 3 pass (the three fixed ones). In all 55 tests were run: the report's own, whose stock helpers had to be written anew because it does not quote them, and five new ones, one of them a control. 50 fail, and 5 pass: four for the fixed findings and the control. "Adapted" means that one call had changed its arguments since, nothing else.

Main moved to 3b42bcb6 (#465, payments on iyzico's page) while this was written. It touches none of these modules, so nothing was run again for it.

| Finding | Verdict | Test run now | Weight | Place |
|---|---|---|---|---|
| 2.1 Pick list mixes two products without batches | STILL WRONG | fails | money, stock or books wrong | `src/modules/stock/src/delivery/picking.rs:142` |
| 2.2 Stock value counts one size only | STILL WRONG | fails | money, stock or books wrong | `src/modules/stock/src/worth.rs:161` |
| 2.6 Mixed priced and unpriced goods leave at no cost | STILL WRONG | fails | money, stock or books wrong | `src/modules/stock/schema.surql:690` |
| 2.9 An order in tonnes ships kilograms | STILL WRONG | fails | money, stock or books wrong | `src/modules/stock/src/delivery/reserving.rs:96` |
| 2.29 Statement file of two accounts on one | STILL WRONG | fails | money, stock or books wrong | `src/modules/bank/src/statement.rs:481` |
| 2.10 Refused serial receipt already received some | STILL WRONG | fails | money, stock or books wrong | `src/modules/stock/src/actions/lots.rs:285` |
| 2.4 Freight on a size reaches no goods | STILL WRONG | fails | money, stock or books wrong | `src/modules/stock/src/landed.rs:335` |
| 2.5 Freight after the goods were sold | STILL WRONG | fails | money, stock or books wrong | `src/modules/stock/src/landed.rs:335` |
| 2.15 Goods sent by the route can be shipped again | STILL WRONG | fails | money, stock or books wrong | `src/modules/stock/src/delivery/reserving.rs:96` |
| 2.27 Billed hours lose currency and discount | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/project/src/work/billing.rs:309` |
| 2.22 Cancelled order's request can be handed on | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/stock/src/hooks.rs:112` |
| 2.3 Line added while a transfer is sent | STILL WRONG | fails | money, stock or books wrong | `src/modules/stock/src/transfers.rs:380` |
| 2.8 Reserving twice at once holds too much | STILL WRONG | fails | money, stock or books wrong | `src/modules/stock/src/delivery/reserving.rs:258` |
| 2.26 One request handed on twice at once | STILL WRONG | new, fails | money, stock or books wrong | `src/modules/stock/src/fulfil.rs:132` |
| 2.16 Pick list offers goods held for another order | UNCLEAR | fails | money, stock or books wrong | `src/modules/stock/src/delivery/picking.rs:217` |
| 2.43 Billed hours invoiced again with the order | UNCLEAR | adapted, fails | money, stock or books wrong | `src/modules/invoice/src/invoices/orders.rs:13` |
| 2.44 1.500 in a CSV read as one and a half | UNCLEAR | fails | money, stock or books wrong | `src/modules/bank/src/statement.rs:755` |
| 2.11 Production and made-to-order in a second company | FIXED ON MAIN (00978fc8) | passes | money, stock or books wrong | `src/modules/stock/src/published/places.rs:147` |
| 2.12 Package half moved | FIXED ON MAIN (19f96911) | passes | money, stock or books wrong | `src/modules/stock/src/packages.rs:576` |
| 2.19 Two shipping charges at once | FIXED ON MAIN (19f96911) | adapted, passes | money, stock or books wrong | `src/modules/stock/src/carriers.rs:392` |
| 2.33 Decimal comma taken as a subgroup | STILL WRONG | fails | data lost | `src/modules/stats/src/caps.rs:153` |
| 2.21 Stock card overwrites a colleague's change | STILL WRONG | fails | data lost | `src/modules/stock/src/levels.rs:306` |
| 2.20 Steps form switches the quality check off | STILL WRONG | fails | data lost | `src/modules/stock/src/routes/actions.rs:173` |
| 2.34 Refused calendar file leaves events behind | STILL WRONG | fails | data lost | `src/modules/meetings/src/calendar/ics.rs:219` |
| 2.7 Shelf life and other days cannot be saved | STILL WRONG | fails | work blocked | `src/modules/stock/src/levels.rs:317` |
| 2.28 Bank account cannot be changed or archived | STILL WRONG | fails | work blocked | `src/modules/bank/src/model.rs:103` |
| 2.39 Foreign currency account cannot be added | STILL WRONG | fails | work blocked | `src/modules/bank/surfaces/accounts.toml:19` |
| 2.36 Closed account cannot be taken off a meeting | STILL WRONG | fails | work blocked | `src/modules/meetings/src/register.rs:547` |
| 2.13 Archived size stops its open order | STILL WRONG | fails | work blocked | `src/modules/stock/src/delivery/picking.rs:216` |
| 2.14 Made-to-order line added after confirming | STILL WRONG | fails | work blocked | `src/modules/stock/src/hooks.rs:71` |
| 2.24 Transfer named twice; goods packed twice | STILL WRONG | fails | work blocked | `src/modules/stock/src/picking_batch.rs:260` |
| 2.25 Batch code wants exact capitals | STILL WRONG | adapted, fails | work blocked | `src/modules/stock/src/delivery/shipping.rs:320` |
| 2.37 No second lunch order after cancelling | UNCLEAR | fails | work blocked | `src/modules/lunch/src/lunch.rs:464` |
| 2.17 Goods on their way missing from the value | STILL WRONG | fails | wrong word or picture | `src/modules/stock/src/worth.rs:260` |
| 2.18 Freight changes the value of past days | STILL WRONG | fails | wrong word or picture | `src/modules/stock/src/worth.rs:217` |
| 2.30 Project money a hundred times too large | STILL WRONG | fails | wrong word or picture | `src/modules/project/surfaces/project.toml:126` |
| 2.42 Lunch prices a hundred times too large | STILL WRONG | fails | wrong word or picture | `src/modules/lunch/surfaces/day.toml:49` |
| 2.31 Calendar file with a time zone | STILL WRONG | fails | wrong word or picture | `src/modules/meetings/src/calendar/ics.rs:123` |
| 2.40 Tickets list ignores its filter at first | STILL WRONG | fails | wrong word or picture | `src/modules/helpdesk/src/desk.rs:457` |
| 2.23 Low-stock bell silent after the point was away | STILL WRONG | new, fails | wrong word or picture | `src/modules/stock/src/levels.rs:502` |
| 2.32 Repeating task goes back to the former person | STILL WRONG | fails | wrong word or picture | `src/modules/project/src/plan.rs:521` |
| 2.35 Emptied box says saved | STILL WRONG | fails | wrong word or picture | `src/modules/helpdesk/src/desk.rs:995` |
| 2.38 Failed notification reported as failed save | STILL WRONG | fails | wrong word or picture | `src/modules/meetings/src/register.rs:617` |
| 2.41 XML escapes kept in CAMT names | STILL WRONG | fails | wrong word or picture | `src/modules/bank/src/statement.rs:865` |

For the three fixed findings the weight is what it was before the fix.

## Notes

### 2.1 Pick list mixes two products without batches

What earlier lines took is counted by batch and shelf only (`picking.rs:142`, `:165`, `:192`, `:230`), so with no batch every product on one shelf shares one count, although the comment says "of the same product". Anybody who presses Ship on an order's card meets it. With two plain products the second one stays "to ship" and can go on the next note, so that half is a short shipment and a second press. With a kit it is final: the kit counts as shipped, its missing part never leaves the books, and its hold stays. A fix is being made in the fork; it was not read.

### 2.2 Stock value counts one size only

Each size has its own running row and its own cost lines, but the value read groups by product and company, keeps the last line (`worth.rs:161`) and hands it to one row (`:258`). README: cost is "per product or variant and company". The Stock value screen, its total and the overview are short for every product received in more than one size, every day, not in a race. Sizes are set up through the assistant or the API today, but received and sold on screens. The books on 153 and the cost of each sale are right; what is wrong is the figure a person closes a month with.

### 2.3 Line added while a transfer is sent

The lines are read at `transfers.rs:380`, before the step's transaction, and adding a line writes nothing that the step also writes, so both commit. The new line is then received without having left. Reached from the transfer's screen, but only when one person adds a line in the moment another presses Send. Fixed by fix/transfer-line-while-sending (fork, not on main): both writes now move the transfer's version and the step refuses when the number of lines changed.

### 2.4 Freight on a size reaches no goods

The update names the product's own row (`landed.rs:335-340`), while a size keeps its row under its own id; nothing checks how many rows changed. The books get the freight, the size does not, so its later sales cost too little. If the default size is on the shelf too, the default gets it. There is no screen for landed costs: it is reached through the assistant or the API only.

### 2.5 Freight after the goods were sold

The delta is added to the running row whatever its quantity, and the next receipt starts from that value. The README and ADR 0036 give the rule for a supplier's bill, that an empty shelf carries nothing and the rest goes to the cost of goods, and ADR 0036 speaks of it carrying "as it carries a landed cost"; the landed cost never got it. Assistant or API only, since landed costs have no screen.

### 2.6 Mixed priced and unpriced goods leave at no cost

The unpriced quantity only grows until the shelf is empty (`schema.surql:690`, the same words at `:1748`), so once it reaches what is on hand the average is unknown (`:681`) and the rest leaves at nought. ADR 0036 says goods with no price have no average, but not that a price already paid may stay behind; here 25 of 100 paid stays on 153 for good. Reached by ordinary use: the receiving form leaves the price open. The mix itself is needed, so a workspace that always types a price never sees it.

### 2.7 Shelf life and other days cannot be saved

The four day fields read a number only (`levels.rs:316-323`), and the card's number boxes send text (`docs/module-contract.md:573`, which names `wire::mentioned_whole` for exactly this). Every manager who uses the product's Stock card meets it, every time. The browser itself was read, not run. The assistant and the API can set the days by sending a number, so nothing kept is lost.

### 2.8 Reserving twice at once holds too much

For a plain product the need is read first and `hold` adds to the row in another transaction (`reserving.rs:258`, `:234`). Kits were put right on main by 19f96911, which writes the larger of the two instead of adding. Reached from the order's card, only by two presses at one moment, and the test uses four. No goods are lost: too much is held, and stays held after the shipment. Fixed by fix/reserve-twice-at-once (fork, not on main) for the amount; that fix says itself that a hold can still land just after a cancellation.

### 2.9 An order in tonnes ships kilograms

The unit is an open text box on a draft order line (`sales/surfaces/order_line.toml:42`); stock carries it beside the number and never converts it, and a second test shows that the delivery note takes 2 off the shelf where 2000 were sold. A move by hand and the supplier-to-customer path do convert. It needs somebody to change the unit away from the product's own, which the form fills in by itself, and the price is then per that unit. How to treat a word such as "box" is a decision, but shipping the bare number is wrong either way.

### 2.10 Refused serial receipt already received some

Each serial is found or made and moved in its own transaction (`lots.rs:285-312`), so a refusal at the third leaves the first two on the shelf, at their share of the price. The receiving screen shows the serials box, so the receipt itself is made on a screen, but a product can be put on serial numbers only through the assistant or the API today (the help says so). A person who corrects the list and tries again is refused for the ones already in.

### 2.11 Production and made-to-order in a second company

Fixed by 00978fc8. The production place now takes the shared PRODUCTION place as well as the company's own (`places.rs:147-166`), and a confirmed order's requests hang from a warehouse of its own company (`routes/demand.rs:44-83`), with a notice when it has none. Both of the report's tests pass now, and main has tests of its own (`tests/routes.rs:934`, `:988`).

### 2.12 Package half moved

Fixed by 19f96911: the lines and the package now move in one transaction, with the version read (`packages.rs:576-602`). Packages inside a package are still a transaction each, but a second try walks on to the ones left behind, as the README now says.

### 2.13 Archived size stops its open order

The pick list, the reservation and the shipping by hand all ask with `receipt_variant`, which refuses an archived size (`picking.rs:216`, `reserving.rs:269`, `shipping.rs:309`); returns use `return_variant`, whose comment says such a size "is still a shelf with goods on it". Archiving a size looks at no orders, but it has no screen: `products.archive_variant` is reached through the assistant or the API only, and the report does not say so. The whole order's delivery card stops loading, all lines included, until somebody restores the size, which is the way round.

### 2.14 Made-to-order line added after confirming

The added-line hook only reserves (`hooks.rs:71-95`), and `after_confirm` writes nothing when the order already has a request. The report leaves out the reach: the order's screen offers its add-line forms only on a draft (`sales/surfaces/order.toml:171`, `:237`, `:330`), so a line gets onto a confirmed order through the assistant or the API only. What is lost is the request; the line is there and can be bought by hand.

### 2.15 Goods sent by the route can be shipped again

What was shipped is counted from delivery notes only, and transfers write none. A second test pressed on: with four ordered and four sent by the route, the Ship button's action sent four more. The number of delivery steps is set on the Routes screen, but the route's transfers are validated only through the assistant or the API, so a workspace that works on screens alone ships once, by the note.

### 2.16 Pick list offers goods held for another order

The pick list reads the shelves and never the holds, and shipping does not either. Reached on the order's card by anybody. The schema says a hold is there "so the same bottle is not promised twice" (`schema.surql:986`) and the help says stock "sets aside" the goods, but no text or test says that a held bottle may not be shipped for somebody else. To decide: does a hold keep goods from other orders, or is it only a promise that the first to ship may overtake; if the second, the card should say whose goods they are. No goods or money go wrong, the first order is left short.

### 2.17 Goods on their way missing from the value

A line out to transit lowers the running value and the line in transit has no cost row, so the screen drops until the transfer is received. The help for this very screen says that a move between two of your own shelves "changes nothing", the field is described as "what the books say" (`worth.rs:34`), and invariant 228 wants the total equal to account 153, which does not move. An existing test (`tests/counts.rs:985`) pins the running row of the shelf, not the screen. The gap closes by itself on receipt.

### 2.18 Freight changes the value of past days

The read takes `landed.day`, the day the draft was written, while the books get the day of posting (`landed.rs:326`); the supplier's bill share beside it uses the books' day. It needs a draft posted on a later day than it was written. Landed costs have no screen, so assistant or API only, but the changed figure is on the Stock value screen. No amount is lost: the total is right from the posting day on.

### 2.19 Two shipping charges at once

Fixed by 19f96911: the line and the record that names its carrier are now one transaction (`carriers.rs:392-420`), so the unique index takes the refused line back with it. The README now says "in the same write".

### 2.20 Steps form switches the quality check off

A field left out reads as false and is written (`actions.rs:172-173`), and the Routes form has no box for it (`surfaces/routes.toml`). The setting can be switched on only through the assistant or the API, and an ordinary receipt does not walk these steps yet, so today a person loses the setting and nothing else.

### 2.21 Stock card overwrites a colleague's change

The card sends the version it read and `set_item` never compares it, though the README lists "An update carries the version it read (`stock.stale`)". Only the one field sent is written, so two people must change the same field of the same product from an old view.

### 2.22 Cancelled order's request can be handed on

The cancel hook only gives the holds back (`hooks.rs:112-123`); nothing writes the `cancelled` state the schema has. The Requests screen keeps the button. It touches only a request that was still open: a made product with no bill or several, or a supplier-shipped one without a single supplier, since purchase requests are handed on at confirmation. A person has to press it, and what comes out is a draft or a request somebody still has to go on with.

### 2.23 Low-stock bell silent after the point was away

The job skips a product with no point (`levels.rs:502`), so an old fall is never closed. The report's own test only looks at the stored day and also fails; a new one plays the whole story with a rise to 104 and a fall to 3 while the point was away, and only one bell rings, where the same story with the point kept rings twice (control, passes). The help promises another alert once stock "rises above it and falls again". If the stock never rose, silence is what the help says, so the case is narrower than the report has it. It heals as soon as the job sees the product above its point.

### 2.24 Transfer named twice; goods packed twice

Neither door looks for a repeat: the pick list only asks whether another open list has the transfer (`picking_batch.rs:260-263`), and packing compares with the shelf, not with what is packed (`packages.rs:303`). Both have no screen, so assistant or API only. No stock moves by either; the list can never be finished with the right goods, and the second package can never be moved.

### 2.25 Batch code wants exact capitals

The batch is compared letter by letter (`shipping.rs:320`), where README and every other door take any case. Shipping one line by hand has no screen: assistant or API only. The refusal is plain and typing the code as stored gets through.

### 2.26 One request handed on twice at once

The state is read, the port is asked, and only then is the request marked done (`fulfil.rs:130-147`); `raise_request` looks for no earlier one with the same origin. A new test with a slow stand-in for purchasing shows both calls getting through. Reached from the request's screen, only by two people in one moment. The stand-in is not the server's own wiring, which was read.

### 2.27 Billed hours lose currency and discount

`line_price` hands over only the bare price and VAT code (`sales/src/published.rs`), the draft gets `discount: None` and no currency. The help says "at the price on the order". A service line opens a project only when it was marked through the assistant or the API (`project.arm_sale_line`); billing itself is a button. The result is a draft that a person still reads and issues.

### 2.28 Bank account cannot be changed or archived

The change needs name, bank and ledger account together (`model.rs:103-111`), and the screen sends the one field that was clicked (`apps/web/src/components/detail.tsx`). Contract rule 17 says an update writes only the fields named, and the README and the screen's own first line say these may change there. Every owner or manager meets it on every correction. The report leaves out a second harm: a caller that sends all three and not `archived` un-archives the account.

### 2.29 Statement file of two accounts on one

Both readers keep the first account number of the file (`statement.rs:401`, `:481`) and all lines go onto the chosen account, against the comment at `:81` that nothing is written "when the file names a different account". The MT940 balance check knows several accounts in one file and lets them pass. Reached on Load a statement file, by a person whose bank sends one file for several accounts. A wrong line can be set aside but not deleted, and can be matched to an invoice.

### 2.30 Project money a hundred times too large

The values are whole minor units and the screens draw them with `money`, which prints what it is given (`apps/web/src/workspace.ts`); the catalog has `kurus` for this. Places: `project.toml:126`, `:136`, `:146`, `task.toml:45`. Anybody who opens a project with costed or invoiced hours sees it. The stored figures and the invoices are right. The test reads the screen file, not a browser.

### 2.31 Calendar file with a time zone

The zone is cut off with the property's parameters and the time is read as UTC (`ics.rs:123-126`). No screen imports a calendar file: assistant or API only. The event is stored at the wrong moment, so it is more than a display fault, but the event can be changed afterwards (`meetings.update_event`).

### 2.32 Repeating task goes back to the former person

`update_task` adds the new person to the list at place 0 and never takes the old one off, and nothing at all when the box is emptied (`tasks.rs`, `plan.rs:505-528`); the next occurrence takes the first of the list (`slice/recurrences.rs:188`). The README says the first of the list is the assignee. A repeat can be set only through the assistant or the API; the change of person is on the task's screen. With two rows at one place the order is chance, so not every change shows it; the emptied box always does.

### 2.33 Decimal comma taken as a subgroup

"One value a line, with an optional subgroup after a comma" is written only in a source comment (`caps.rs:145`); the help asks for "one value per line" and the label says Readings. So `9,98` becomes 9 in subgroup 98 without a word, the digits after the comma are gone, and a study's readings cannot be changed. Reached on the capability form by anybody who types numbers the Turkish or German way. The way back is a new study.

### 2.34 Refused calendar file leaves events behind

Each event is its own write (`ics.rs:219-231`) and nothing knows an event by its UID, so loading the corrected file doubles the first ones. No screen imports a file: assistant or API only, twenty events at most. Nothing is lost; there are events too many, and no action deletes an event.

### 2.35 Emptied box says saved

Contract rule 17 asks for "not mentioned" and "clear this" to be told apart; the article's category (`desk.rs:995`) and a task's planned hours (`project/src/work/tasks.rs:194`) read null as not sent. Both are boxes on screens. The comment "a field not sent keeps what it was" does not cover a null. Tags are not on the article's screen, and an empty article text cannot be published anyway, so the category and the hours are what people meet; typing 0 hours is a way round.

### 2.36 Closed account cannot be taken off a meeting

`uninvite` uses the lookup made for inviting, whose comment speaks of who may be invited, while the list offered (`register.rs:160`) still has the person. Reached on the meeting's screen, for a planned meeting and a guest whose account was switched off meanwhile. All that stays is a name on the list.

### 2.37 No second lunch order after cancelling

The check counts cancelled orders and the unique index does too (`lunch/schema.surql:85`). README: "One order a person a day", which can be read either way; the refusal says "You already have an order for this day", which is then not so. To decide: may somebody who cancelled before the cut-off order again. No screen orders lunch yet, so assistant or API only, and the money does come back.

### 2.38 Failed notification reported as failed save

The row is written, then `tell(...).await?` gives the bell's error to the person (`register.rs:480`, `:527`, `:617`). The same file does it right when a meeting is planned from a deal, and its comment names the harm: "handing a failed bell back would make the caller plan another". The test breaks the notification table on purpose; in real life the bell rarely fails, so this is rare. Pressing again adds a second action item, but does not invite twice.

### 2.39 Foreign currency account cannot be added

The action takes a currency, falls back to TRY and never changes it (`banking.rs:187`), and the form has no box for it; the help lists the four boxes without saying lira only. So the euro account that a euro invoice asks for cannot be made on a screen. The assistant or the API can make it. A person who does not notice has a euro account kept in lira, which can then only be archived, and that is broken too (2.28).

### 2.40 Tickets list ignores its filter at first

The filter box starts on Not settled, the screen's own query names no state, and no state means all (`desk.rs:457`). The action items screen of meetings has the same shape and reads no state as open, so the two sides agree there. Everybody who opens Support tickets sees solved ones too until they press Show. The help says nothing on what the list opens with.

### 2.41 XML escapes kept in CAMT names

The text is copied as it stands (`statement.rs:865`) and nothing decodes it later. Reached on Load a statement file, for a name or text with `&`, `<` or a quote mark. The amount and the line are right; the name looks odd, a rule or search with the real name misses, and the name score of a suggested match drops a little.

### 2.42 Lunch prices a hundred times too large

Prices are whole kurus and the column says `money`. The label reads "Price, kurus", so a reader sees 1,250.00 lira under a heading in kurus. Everybody who opens Lunch sees it; the balance beside it has no format and is right. A fix is being made in the fork; it was not read. The test reads the screen file.

### 2.43 Billed hours invoiced again with the order

The guard looks for an invoice made from the order only, and the hours' invoice does not name the order. The README says "Billing the project's hours is separate" and nothing says what becomes of the order line. To decide: does a line that opened a project bill by its hours only, or as sold, and so which of the two invoices leaves it out. Marking a line is assistant or API only; both invoices are drafts a person issues.

### 2.44 1.500 in a CSV read as one and a half

A lone mark is always the decimal mark (`statement.rs:753-758`). The existing test loads `10.005` and expects 10.01, and the help says amounts are rounded half-up, so three decimals are accepted on purpose; but the product's own import refuses exactly this number because its two readings "are a thousandfold apart" (`platform/src/import/value.rs`). To decide: refuse a lone point before three digits here too, or read the mark from the rest of the file. Reached on Load a statement file; a file that writes 1.500,00 is read right, so it needs whole amounts without decimals.

## Shared causes

- **A key without the size.** 2.1 (the count of what was picked, no product and no size), 2.2 (the value) and 2.4 (freight) all name a product where stock keeps a row per size.
- **Read first, write in another transaction.** 2.3, 2.8 and 2.26. The same pattern was behind 2.12 and 2.19, now fixed. 2.10 and 2.34 are its sequel: several writes for one document, with no way back.
- **Landed costs were left behind.** 2.4, 2.5 and 2.18: the supplier's bill share (`value_share.rs`) answers all three questions, the landed cost none.
- **Two ways to ship.** 2.14, 2.15 and 2.22: the hooks for a new line, a cancellation and a shipment know the delivery note, not the route and its requests.
- **An update that misreads what the screen sends.** 2.7, 2.20, 2.28 and 2.35: text for a number, a field left out, a null (contract rule 17). 2.21 is the version that is sent and not looked at.
- **Minor units drawn as major ones.** 2.30 and 2.42.
- **One comma or point, two meanings.** 2.33 and 2.44.
- **Nothing says what an order line that opened a project is for.** 2.27 and 2.43.

## What the report exaggerated

- 2.8: half of it, the kits, was fixed on main meanwhile; what is left needs two presses at one moment.
- 2.14: rated like the rest, but no screen adds a line to a confirmed order.
- 2.1: for two plain products the rest can be shipped with a second press; only the kit is lost for good.
- 2.4, 2.5, 2.18: it does not say that landed costs have no screen.
- 2.23: only when the stock rose while the point was away; its test looks at a stored day, not at the bell.
- 2.2: the books and the cost of sales are right; only the value screen and the overview are wrong.
- 2.13: it does not say that no screen archives a size.
- 2.31, 2.34: it does not say that no screen imports a calendar file.
- 2.35: of the four fields it names, two are on a screen.
- 2.22: a purchase request is handed on at confirmation, so mostly made goods are touched.

## Not in this table

Nothing was left out of the table.

## Not checked

- No browser was run. What the screens send and show (2.7, 2.28, 2.30, 2.35, 2.40, 2.42) was read in the screen files and the web client.
- The fixes for 2.1 and 2.42 that are being made elsewhere were not read. The fork's fixes for 2.3 and 2.8 were read, not run.
- 2.26 was tested with a stand-in for purchasing, not with the server's own wiring, which was read.
- The transfers left as drafts after a cancellation (2.22) and the hold that lands after a cancellation (2.8) were only read.
- The Turkish and German help and texts were not compared with the English.
- The modules' own test suites were not run; only the tests for these findings.
- Departments has no finding, so nothing of it was checked.
