# Check of modules 4

Modules: campaigns, content_templates, crm, ohs, partners, quality, recall, workplace. Checked on main at 00978fc8. Of 41 findings: 37 STILL WRONG, 1 FIXED ON MAIN, 1 INTENDED, 2 UNCLEAR. 51 tests were run now: 47 fail as claimed or as the new check expects. The 4 that pass are the report's test for 4.15, a control for 4.25, and two checks of a way round or of what still works (4.13, 4.18).

Main moved to 3b42bcb6 (#465, payments on iyzico's page) while this was written. It touches none of these modules, so nothing was run again for it.

| Finding | Verdict | Test run now | Weight | Place |
|---|---|---|---|---|
| 4.23 A batch's pack mixes in another product's batch with the same code | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/recall/src/packs.rs:329` |
| 4.5 A lead dragged to another pipeline's stage leaves the Pipeline figures | STILL WRONG | fails | money, stock or books wrong | `src/modules/crm/src/pipeline/leads.rs:400` |
| 4.24 An incident is closed while its work order in another company is open | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/ohs/src/incidents.rs:628` |
| 4.14 An SMS campaign sent from an old copy sends and charges, then says somebody changed it | STILL WRONG | fails | money, stock or books wrong | `src/modules/campaigns/src/sms.rs:328` |
| 4.39 A month's catering heads and cost leave out what is past 2000 records | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/workplace/src/catering.rs:92` |
| 4.3 An older consent typed in after a withdrawal puts the person back on the list | STILL WRONG | fails | data lost | `src/modules/campaigns/src/sending/consent.rs:116` |
| 4.2 Merging two leads leaves the WhatsApp conversation on the hidden one | STILL WRONG | fails | data lost | `src/modules/crm/src/merge.rs:538` |
| 4.4 Bounces behind the newest 200 mails are never recorded | STILL WRONG | fails | data lost | `src/modules/campaigns/src/mailing.rs:745` |
| 4.16 A reader who clicked first is never counted for the subject trial | STILL WRONG | fails | data lost | `src/modules/campaigns/src/sending/tracking.rs:169` |
| 4.25 Two partners cannot be joined when only the newer one has the tax number or GLN | STILL WRONG | adapted, fails | work blocked | `src/modules/partners/src/merge.rs:327` |
| 4.26 The new partner form has no country, so a foreign tax number is refused | STILL WRONG | adapted, fails | work blocked | `src/modules/partners/surfaces/form.toml:135` |
| 4.27 Meal marks close at the hour of the company one is working in | STILL WRONG | adapted, fails | work blocked | `src/modules/workplace/src/cafeteria.rs:342` |
| 4.8 Emptying Subject or Category on a ready text, or Worth or Likelihood on a lead, keeps the old value | STILL WRONG | fails | work blocked | `src/modules/content_templates/src/texts.rs:222` |
| 4.12 Add recipients and segments leave out customers after the first 5,000 by name | STILL WRONG | fails | work blocked | `src/modules/partners/src/published.rs:568` |
| 4.7 A campaign can be scheduled for after its own expiry, and then never goes | STILL WRONG | fails | work blocked | `src/modules/campaigns/src/sending.rs:541` |
| 4.6 A second company can never switch its inquiry form on | STILL WRONG | fails | work blocked | `src/modules/crm/src/pipeline/form.rs:53` |
| 4.20 Merging asks for the other lead's id, which no screen shows | STILL WRONG | new, fails | work blocked | `src/modules/crm/surfaces/lead.toml:221` |
| 4.19 A ready text put away cannot be found or brought back | STILL WRONG | new, fails | work blocked | `src/modules/content_templates/src/texts.rs:122` |
| 4.32 A checklist's runs past the latest 200 are on no screen | STILL WRONG | adapted, fails | work blocked | `src/modules/quality/src/checklists.rs:81` |
| 4.9 A reveal rule without a country, or without a page, is refused | STILL WRONG | fails | work blocked | `src/modules/crm/src/reveal.rs:575` |
| 4.22 A reveal rule cannot be switched off from the screen | STILL WRONG | new, fails | work blocked | `src/modules/crm/surfaces/reveal.toml:64` |
| 4.34 A search for a check point or a checklist looks only in the first 1000 names | STILL WRONG | adapted, fails | work blocked | `src/modules/quality/src/issues.rs:129` |
| 4.18 A won lead given an existing customer on its card gets no deal | UNCLEAR | fails | work blocked | `src/modules/crm/src/pipeline/leads.rs:93` |
| 4.15 A lead is refused because another company's assignment rule came first | FIXED ON MAIN (00978fc8) | passes | work blocked | `src/modules/crm/src/depth.rs:470` |
| 4.1 Every campaign mail shows raw image markup, and opens are never counted | STILL WRONG | fails | wrong word or picture | `src/modules/campaigns/src/sending/tracking.rs:48` |
| 4.10 A company whose name has a non-ASCII capital is never recognised | STILL WRONG | fails | wrong word or picture | `src/modules/crm/src/mine.rs:246` |
| 4.28 A partner whose name has capitals outside ASCII is not known by its own name | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/partners/src/published.rs:762` |
| 4.13 An applied activity plan is on nobody's activity list until the lead is opened | STILL WRONG | fails | wrong word or picture | `src/modules/crm/src/plans.rs:672` |
| 4.30 The mail add-in names an archived partner in place of the one in use | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/partners/src/addin.rs:46` |
| 4.29 An IBAN or a foreign tax number with a letter of another alphabet panics | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/partners/src/depth.rs:88` |
| 4.31 Starting an investigation answers with an error although it was started | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/ohs/src/incidents.rs:516` |
| 4.17 SMS campaigns and consent evidence stop at 200, SMS counts at 2,000 | STILL WRONG | fails | wrong word or picture | `src/modules/campaigns/src/iys.rs:310` |
| 4.33 The photo sent with an incident is shown nowhere | STILL WRONG | new, fails | wrong word or picture | `src/modules/ohs/surfaces/incident.toml:113` |
| 4.35 A join leaves the company with two default addresses | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/partners/src/merge.rs:351` |
| 4.36 A partner that moves keeps its old place on the map | UNCLEAR | adapted, fails | wrong word or picture | `src/modules/partners/src/actions.rs:90` |
| 4.38 The map stops at 2000 partners and gives 2000 as their number | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/partners/src/places.rs:314` |
| 4.21 Three stored codes have no words: bounced, mined, revealed | STILL WRONG | new, fails | wrong word or picture | `src/modules/campaigns/schema.surql:83` |
| 4.40 The daily pass forgets at most twenty packs | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/recall/src/packs.rs:219` |
| 4.41 I will not eat is offered after the cut-off and always refused | STILL WRONG | new, fails | wrong word or picture | `src/modules/workplace/surfaces/menu.toml:31` |
| 4.11 A lead made from WhatsApp is not offered the leads with the same number | STILL WRONG | fails | wrong word or picture | `src/modules/crm/src/inbound/write.rs:65` |
| 4.37 Joining a customer and a supplier leaves only the older one's kind | INTENDED | adapted, fails | wrong word or picture | `src/modules/partners/src/merge.rs:327` |

## Notes

### 4.1 Every campaign mail shows raw image markup, and opens are never counted

The picture tag is added to the words, and the outbox sends the body as one plain text part (`src/platform/src/mail.rs:372`); no other path sends it. So every recipient of every campaign reads the tag above the withdrawal line. The README promises an open link and counted links; in plain text no picture is loaded, and a bare web address in the text is not made a counted link. The test proves the stored body; that it leaves as plain text is read. It is the finding most people see, though nothing is lost but the open counts.

### 4.2 Merging two leads leaves the WhatsApp conversation on the hidden one

The merge moves activities, tags and files; nothing in `merge.rs` names the WhatsApp thread or its messages, and a message that finds its thread goes to the thread's own lead without asking `merged_into` (`src/modules/crm/src/inbound/place.rs`). The test shows the kept lead with no message, both for the one before and the one after the merge. Reached from the lead's Merge form, though that form asks for an id no screen shows (4.20), so today mostly through the action or an assistant. The messages are not deleted but nobody is led to them. That a deal's own lead is not moved either was only read.

### 4.3 An older consent typed in after a withdrawal puts the person back on the list

`record_consent` sets `withdrawn_on = NONE` whatever the day given, and the next campaign queues a mail to that address. The comment above it says "given again after a withdrawal with its new day", so a later consent is what was meant, and an older day is not. Reached from Mail consents by anybody who types an old paper form in late. The day of the withdrawal is gone from the row. An existing test uses an earlier day after an erasure, by accident as it looks, and would need a new day with the fix. What to do on the same day has to be decided.

### 4.4 Bounces behind the newest 200 mails are never recorded

The sweep asks for 500, the platform gives at most 200 (`src/platform/src/page.rs:31`), and the cursor is not followed. The report says that refused addresses are mailed again. That is too strong: the outbox keeps its own list of refused addresses and holds back every later mail to one for 90 days (`src/platform/src/outgoing/worker.rs:125`, `src/platform/src/outgoing/retention.rs`). What is really lost is the bounce on the campaign and the mark on the address, a place in the day's share for each later campaign, and the protection after the 90 days. Fixed by fix/campaign-bounces-past-newest (fork, not on main), which reads only the undelivered campaign mails and follows the cursor to the end.

### 4.5 A lead dragged to another pipeline's stage leaves the Pipeline figures

`move_to` compares only the company of the stage. A deal in the same case is refused with `crm.stage_other_pipeline` (`src/modules/crm/src/deals/moving.rs`). The figures keep only the stages of the Sales pipeline (`src/modules/crm/src/pipeline/figures.rs:66`), so the active lead is in no row and in no total. Reached from the leads board, whose columns are all stages (`src/modules/crm/surfaces/leads.toml:131`), once somebody added a second pipeline. Nothing is lost: the lead stays in the list, the forecast reads leads by closing day, and dragging it back restores the totals.

### 4.6 A second company can never switch its inquiry form on

The row is created at version 1 and then looked for at version 0, so the save rolls back as `crm.stale` every time. Reached from Website form while working in the second company. The report leaves out something larger: the public page reads the form as the machine, which means the first company's (`src/apps/server/src/inquiry_form.rs:97`, `src/modules/crm/src/pipeline.rs:92`). So even with this fixed the second company's form would be served to no visitor, and its setting would do nothing. Newer main changed the file (#464) but not this part.

### 4.7 A campaign can be scheduled for after its own expiry, and then never goes

`schedule` does not read `retention_until`, and the job starts only campaigns whose expiry is still ahead (`src/modules/campaigns/src/sending/dispatch.rs`). That an expired campaign may not send is written in the README and meant; that the screen accepts such a time and says Scheduled is not. Reached from the campaign's own Schedule form. It can be taken back to a draft and given another time, as long as the content has not been erased.

### 4.8 Emptying Subject or Category on a ready text, or Worth or Likelihood on a lead, keeps the old value

The screen sends `null` for an emptied box (`src/apps/web/src/components/detail.tsx`), and contract rule 17 says that `null` clears. These four fields are written with `?? old`, so the save answers success and the old value is back. Both tests fail. For the lead (`src/modules/crm/src/pipeline/leads.rs:342`) typing 0 works, so little is lost. For a ready text there is no way at all to take the subject or the category away, so a text that once had a subject keeps it. The cost of a campaign is written the same way (read only).

### 4.9 A reveal rule without a country, or without a page, is refused

An empty text is written where the schema takes only NONE or a filled value, although the schema's own comment says that an empty country or page matches every one. Both cases still fail with `db.invalid_value`. Reached from the Website reveal screen. The weight is small today: `crm.reveal_visitor` is an action that no page of the product calls, so no rule has any effect until a site is wired to it.

### 4.10 A company whose name has a non-ASCII capital is never recognised

The asked name is lowered in Rust for ASCII letters only and compared with the database's full lower case. Three page views of one company still make three leads. A mining run repeated from the Lead mining screen uses the same function and would do the same for a company without a known e-mail (read). It costs no second credit, because a company is charged once by its reference. The report's three page views are possible only for a caller of the action.

### 4.11 A lead made from WhatsApp is not offered the leads with the same number

The lead keeps the bare digits, every other lead keeps E.164 with a plus, and the duplicate finder compares them as they are (`src/modules/crm/src/duplicates.rs:132`). The README says leads are offered by "its phone as E.164". The report leaves out that a message from a number which exactly one lead has goes to that lead and makes no new one, because the inbound door compares digits. So it takes two or more earlier leads with the number, a partner who is not a customer, or a lead typed in after the WhatsApp one. No merge happens by itself either way.

### 4.12 Add recipients and segments leave out customers after the first 5,000 by name

`reachable` ends with `ORDER BY name LIMIT 5000` with no cursor and no sign that it was cut. Used by Add recipients and twice by the mailing lists and segments. Only a workspace with more than 5,000 partners with an address and the chosen kind and city is hit; choosing city by city goes round it. Those left out are not mailed and nothing says so.

### 4.13 An applied activity plan is on nobody's activity list until the lead is opened

Every other writer of a lead's activity copies it to the platform's list; `apply` does not, and opening the lead does it later. The report's "no reminder of today's call" is wrong: the morning job reads the lead's own activities and tells the person on the day (`src/modules/crm/src/pipeline/activities.rs`, `due_today`), which a new test confirms. So what is missing until somebody opens the lead is the row on My activities. Reached from the activity plan's screen.

### 4.14 An SMS campaign sent from an old copy sends and charges, then says somebody changed it

The version is first compared in the closing update, after the loop that sends and charges; adding numbers also writes before it compares. Both tests still fail at the claimed line. There is no screen for adding SMS numbers or sending (the help says so), so only a caller of the actions meets it. No number is messaged twice, because each is claimed first; what goes wrong is that numbers the sender had not seen are sent to and paid for, and the campaign stays a draft.

### 4.15 A lead is refused because another company's assignment rule came first

Fixed by 00978fc8 (#464). `assign_lead` and `assign_deal` now read only the rules of the record's own company before choosing, and the README says so. The report's test passes unchanged.

### 4.16 A reader who clicked first is never counted for the subject trial

`clicked` sets `opened_at` but does not call `trial::count_open`, and `opened` then finds the recipient already opened and does not count either, against its own comment that one pixel has to move both. The test still fails with the clicked subject losing. No screen starts a trial (the help says so), and with plain text mail neither opens nor clicks are recorded at all (4.1), so this cannot be met before 4.1 is fixed.

### 4.17 SMS campaigns and consent evidence stop at 200, SMS counts at 2,000

The evidence list still ends at 200 with no cursor and no search on the SMS screen. The list of SMS campaigns (`src/modules/campaigns/src/sms.rs:105`) and the counts over the first 2,000 numbers (line 124) were only read. Sending reads the evidence by number and is right. Importing the evidence of one number again brings it to the top of the list.

### 4.18 A won lead given an existing customer on its card gets no deal

`update` writes the customer and no deal, and the button that makes one goes away. The README and the help describe two ways only: winning with a customer linked, or Make the customer afterwards. A new test shows a way round: reopen the lead and win it again, and the deal is there; Open a deal and Make a quote also work. So nothing is blocked for good. To decide: whether linking a customer to a won lead should open its deal, or whether the card should say that none was opened.

### 4.19 A ready text put away cannot be found or brought back

The list always asks for `archived = false`, its filter has no `includeArchived`, and `content_templates.restore` is on no surface. Contract rule 16 asks for both, and the header of `text.toml` promises "put away and brought back". The text is kept and the action exists, so it can be brought back through the API with its id. Two new tests fail: no screen names the action, and the filter drops the ask without a word.

### 4.20 Merging asks for the other lead's id, which no screen shows

The field is a plain text box whose example is "The other lead's id", with no picker. The table of possible duplicates below it shows names and flags only, and the web client keeps the open record in the browser's state, not in the address, so the id cannot be read off there either. In the web client a person therefore cannot merge two leads. An assistant or an API caller can. The new test only states that the field has a picker.

### 4.21 Three stored codes have no words: bounced, mined, revealed

None of the dictionaries has `campaigns.reason.bounced`, `crm.source.mined` or `crm.source.revealed`. The client shows a missing word as its raw key, on purpose, so the person reads `campaigns.reason.bounced` on a skipped recipient and `crm.source.mined` on a found lead. The two sources are also missing from the choices on the lead card (`src/modules/crm/surfaces/lead.toml:90`). `revealed` cannot arise from the product's own pages today.

### 4.22 A reveal rule cannot be switched off from the screen

`crm.archive_reveal_rule` is on no surface and the rules table has no row action. The switch above it turns the whole feature off, which the report does not mention, so spending can be stopped from the screen, only not for one rule. As in 4.9, nothing in the product looks a visitor up by itself today.

### 4.23 A batch's pack mixes in another product's batch with the same code

`story` asks stock's `trace` for the code alone and never compares the `sku` each line carries, while `stock_lot` is unique only on product and code. The test asks for the pack of one product's `B-7` through the module's own actions and finds the purchase and the delivery of the other product's `B-7` in `pack.txt`. Two products must share a batch code, which date-like codes do easily. The pack screen shows neither the text nor its link, so the wrong names reach a person only through the pack's file or link, and the ledger itself is right: what is wrong is the document made for a recall. Fixed by fix/recall-pack-one-product (fork, not on main): it keeps only the lines whose `sku` and code are the lot's own.

### 4.24 An incident is closed while its work order in another company is open

`published::jobs` leaves out the jobs of companies the person is not in, and `close` never compares how many came back with how many the incident names. The README and the English help both say that an incident closes only when every linked work order is closed or cancelled, so this breaks a written rule. The test does it through report, investigate, causes, add an action and close, with managers of two companies. It needs a workspace with two companies and a manager who is in only one of them; the work order itself stays open and visible in its own company. The weight is chosen because a safety register then says a thing that is not so.

### 4.25 Two partners cannot be joined when only the newer one has the tax number or GLN

The kept partner is given the number while the other still holds it, and the unique index refuses the whole join as `db.duplicate`. Both cases fail, and a control join without a number goes through. The help describes this very case: the older one is kept and fills what it left empty from the other. There is no join on any screen, so an API caller or an assistant meets it. Nothing is lost: the join is refused whole. The way round is to empty the number on the newer one, join, and type it on the kept one.

### 4.26 The new partner form has no country, so a foreign tax number is refused

No field of the form is `country`, and no country is read as Turkey, so `DE123456789` is refused on the tax number box. Everybody who adds a foreign customer with a tax number meets it, and so does a spreadsheet loaded through the form. The partner's own screen has the country (`src/modules/partners/surfaces/partner.toml:134`), so saving without the number and adding both there works; the message does not say so.

### 4.27 Meal marks close at the hour of the company one is working in

`menus`, `menu` and `mark` read the settings of the current company, while the menus of all of the person's companies are in one list. The test opens the other company's menu at eleven: it closes at 15:00, is shown as closing at 10:00 and is refused. The other way round a mark is taken after that kitchen has counted (read, not run). Only somebody who belongs to two companies with different hours is hit, and switching company gives the right hour.

### 4.28 A partner whose name has capitals outside ASCII is not known by its own name

The same fold as 4.10, on the partner's side: a name in ASCII capitals is known, three names with a Turkish or a German capital are not. Its only caller is the lead finder (`src/modules/crm/src/mine.rs`), so what follows is an existing customer coming back as a new lead. A matching e-mail address still catches it. Lists, search and the duplicate finder fold properly and are not touched by this.

### 4.29 An IBAN or a foreign tax number with a letter of another alphabet panics

Both functions cut the text by byte before they know it is ASCII; both tests end in the claimed panic (`src/modules/partners/src/tax.rs:162` is the other). Nothing is written before it. A write with a retry key catches the panic and answers `shell.failed`, a general error with no box marked (`src/platform/src/once.rs`). The tax number is on the partner's screen, for a Cypriot or a French number with one wrong letter; a bank account has no form there, so that half is for callers of the action.

### 4.30 The mail add-in names an archived partner in place of the one in use

The query takes the oldest partner with the address and never asks for `archived`. The other two look-ups by address in the module do. It needs two partners with one address, the older put away, which is what a clean-up of duplicates leaves. A mail logged from the add-in would then go on the archived card. The product ships the manifest and the two actions, not a finished add-in, so only a workspace that set one up meets it.

### 4.31 Starting an investigation answers with an error although it was started

The step is written and then the bell's failure is handed back, where `report` in the same file ignores it with a comment saying why. The test breaks the notification table with an event, as the module's own test does. In use it takes a database error at that moment, so it is rare. The state is right after a reload; the investigator has then not been told.

### 4.32 A checklist's runs past the latest 200 are on no screen

The runs are read only under their checklist with `LIMIT 200`, and no action lists runs. After 200 newer runs the first one, still open, is not among them. A checklist run once a day gets there in about seven months, one run every shift sooner. For checks the comment says "its last two hundred" on purpose; here the comment says "its runs", so the cut is not stated. The rows are kept and can be read by id.

### 4.33 The photo sent with an incident is shown nowhere

The report form asks for a photo and the help mentions it, but the incident's screen has no row for it and nothing reads `hasPhoto` (`src/modules/ohs/src/incidents.rs:172`). The file is kept and named on the incident, so it can be read through the files actions. A picture of an injury may be a health detail, which this module shows to its health readers alone, so who sees it has to be decided with the fix. The new test only states that the screen names the photo.

### 4.34 A search for a check point or a checklist looks only in the first 1000 names

Both lists read 1000 rows by name and search afterwards, with `next_cursor` always none (`src/modules/quality/src/checklists.rs:51` is the other). The last name of 1001 is not found by its full name. No other screen lists them. Only a workspace with more than a thousand is hit; for checklists the ones in use come first.

### 4.35 A join leaves the company with two default addresses

The addresses move with their marks, and the schema says one address under a company may be the default. The mark is shown on the customer portal's account page and nothing else reads it: no document takes its address from it. Choosing one address again clears the others. Joining is an action without a screen, as in 4.25.

### 4.36 A partner that moves keeps its old place on the map

Changing the city leaves the coordinates. The schema says they are filled when somebody asks and nothing is looked up in the background. Clearing them would also throw away coordinates typed exactly, each time an address is only corrected. No screen fills or shows coordinates but the map, which today is a table with a count, so only a workspace that sets them through the action has any. To decide: clear them, keep them, or mark them as out of date.

### 4.37 Joining a customer and a supplier leaves only the older one's kind

The comment of `merge` states the rule for every field: "The fields the kept one left empty are filled from the other; where both say something, the kept one speaks." A kind is never empty, so the kept one's stands, and the help says the same in other words. The behaviour is as the report describes, and the joined partner is then missing from the purchase order's picker. Whether two different kinds should become `both` is a fair wish, but it is a change of the written rule. The kind can be changed on the partner's screen in one click.

### 4.38 The map stops at 2000 partners and gives 2000 as their number

The count is the number of rows read. With 2001 partners it says 2000 and the last name is missing. Coordinates get on a partner only through an action that no screen offers, so 2,000 partners with a place is a case for an integration only.

### 4.39 A month's catering heads and cost leave out what is past 2000 records

Both totals are added up from the rows read, at most 2000, and the answer has no sign that it was cut. The test writes 2001 records of one head and reads 2000. Two thousand catering records in one month is far beyond what one kitchen writes, so this is a limit few will ever meet; the records themselves are kept.

### 4.40 The daily pass forgets at most twenty packs

The job runs once a day and takes twenty. With 25 packs past their day, five still say Ready after the pass. The help says that the files go when the seven days pass. The link stops by its own date, so what stays longer is the files and the word on the screen. It needs more than twenty packs asked for on one day.

### 4.41 I will not eat is offered after the cut-off and always refused

The button's only condition is that the person said yes, and the action refuses after the cut-off. The new test reads the menu after the hour: the button is there, beside the text that marks have closed, and pressing it is refused. The help says that a mark cannot be changed then, so the refusal is right and only the button is wrong.

## Shared causes

- A list or a sum is read with a fixed limit, without a cursor and without saying that it was cut: 4.4, 4.12, 4.17, 4.32, 4.34, 4.38, 4.39, 4.40.
- Text is lowered in Rust for ASCII letters only and then compared with the database's own lower case: 4.10 and 4.28. One fix on both sides mends both.
- The join of two records forgets a part of them: 4.2 for leads; 4.25 and 4.35 for partners (4.37 is the written rule).
- Somebody works in several companies, and the code asks the current company or hides the others' rows without counting them: 4.6, 4.24, 4.27 (4.15 was the same and is fixed).
- An action exists and no screen has it: 4.19, 4.22; 4.20 is close, since its form cannot be filled in.
- An optional value is lost between the screen and the database: 4.8 (null read as not said) and 4.9 (nothing written as an empty text).
- Campaign mail is plain text while the counting expects HTML: 4.1, and through it 4.16.
- The step is written and a later check or bell turns the answer into an error: 4.14 and 4.31.

## What the report exaggerated

- 4.4: a refused address is not simply mailed again; the outbox itself holds it back for 90 days.
- 4.13: the person is told on the morning of the day; only the row on My activities is missing.
- 4.6: larger than said in one way: the public page serves only the first company's form, so switching the second one on would do nothing.
- 4.9 and 4.22: no page of the product looks a visitor up, so a rule has no effect and spends nothing by itself.
- 4.11: with exactly one earlier lead of that number the message goes to that lead.
- 4.18: reopening and winning again gives the deal.
- 4.23: the ledger is right, and the pack's text and link are on no screen.
- 4.25, 4.35, 4.37: no screen joins partners. 4.36 and 4.38: no screen fills coordinates.
- 4.2: the merge form cannot be filled in from the web client (4.20), so it is met mostly through the action.
- 4.14 and 4.16: no screen; the report says so.

## Not in this table

None.

## Not checked

- No screen was opened in a browser. What the client shows was read in its code.
- Only the tests of these findings were run, not the modules' full suites.
- Read only, inside findings whose main claim was run: a deal's lead after a merge (4.2), the mining run (4.10), the late mark after the kitchen counted (4.27), the lists and counts of SMS campaigns (4.17), a campaign's cost (4.8), and that mail leaves as plain text (4.1).
- New tests for 4.19 (one of two), 4.20, 4.21, 4.22 and 4.33 only state that a screen or a dictionary names the thing; they prove an absence and no more.
- The look-alike in `src/modules/bank` that the report names under 4.29 belongs to other modules and was not run.
- German and Turkish help was not read.
