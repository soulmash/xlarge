# Check of modules 3

Checked on upstream main 00978fc8. Of 38 findings 30 are still wrong, 6 are fixed on main, 1 is intended and 1 needs a decision. 46 tests were run now: 37 fail as the findings say, 9 pass (7 on what was fixed, 2 controls). 37 of the 38 findings have a test; one (3.13) was only read.

Main moved to 3b42bcb6 (#465, payments on iyzico's page) while this was written. It touches modules of this list: the tests of website and company_events were run again there, with the same results, and the places in the files it moved were brought up to date.

| Finding | Verdict | Test run now | Weight | Place |
|---|---|---|---|---|
| 3.26 Each press of "send" on a short order asks purchasing again | STILL WRONG | fails | money, stock or books wrong | `src/modules/subcontracting/src/orders.rs:670` |
| 3.7 Pressing Pay changes the delivery method to the first in the list | STILL WRONG | adapted, fails | money, stock or books wrong | `src/modules/website/src/draw/commerce.rs:236` |
| 3.25 What the subcontractor records as returned is never shown to the workshop | STILL WRONG | fails | money, stock or books wrong | `src/modules/subcontracting/src/orders.rs:832`, `src/modules/subcontracting/src/model.rs:100` |
| 3.1 A sold-out paid ticket still takes the money for a waiting place | FIXED ON MAIN (f928feff) | adapted, passes | money, stock or books wrong | `src/modules/website/src/tickets.rs:321` |
| 3.2 A ticket paid for after fifteen minutes is money with no seat | FIXED ON MAIN (f928feff) | adapted, passes | money, stock or books wrong | `src/modules/website/src/tickets.rs:230`, `src/modules/payment/src/engine.rs:323` |
| 3.3 Shop terms saved while a customer is paying leave no order | FIXED ON MAIN (4eee5ecb) | adapted, passes | money, stock or books wrong | `src/modules/website/src/cart/checkout.rs:457` |
| 3.4 Signing in while a cart is being paid loses its order | FIXED ON MAIN (4eee5ecb) | adapted, passes | money, stock or books wrong | `src/modules/website/src/cart/carts.rs:95` |
| 3.23 Authorising an inspector for a second region takes the first away | STILL WRONG | fails | data lost | `src/modules/inspection/src/register.rs:277`, `src/modules/inspection/surfaces/authorisations.toml:52` |
| 3.15 Saving the shop terms screen without typing erases the terms | STILL WRONG | adapted, fails | data lost | `src/modules/website/surfaces/shop.toml:38` |
| 3.14 What the buyer types on the extra lines is on no order | STILL WRONG | adapted, fails | data lost | `src/modules/website/src/cart/checkout.rs:69` |
| 3.27 Changing an exhibitor's description wipes the website and the booth | STILL WRONG | fails | data lost | `src/modules/company_events/src/exhibit.rs:131` |
| 3.20 Changing a public partner takes it off the site | STILL WRONG | adapted, fails | data lost | `src/modules/website/src/showcase.rs:71`, `:145` |
| 3.5 Card payment cannot be started from the cart or the event page | STILL WRONG | new, fails | work blocked | `src/modules/website/src/draw/commerce.rs:293`, `src/apps/server/src/site/shop.rs:278` |
| 3.10 One bad line or method turns the whole cart page into "page not found" | STILL WRONG | adapted, fails | work blocked | `src/modules/website/src/cart/pricing.rs:405`, `:66`, `src/apps/server/src/site/shop.rs:287` |
| 3.22 Withdrawing an inspector's authorisation is always refused | STILL WRONG | fails | work blocked | `src/modules/inspection/surfaces/authorisations.toml:73`, `src/modules/inspection/src/model.rs:158` |
| 3.36 A vehicle contract or an emergency contact cannot be ended or corrected from any screen | STILL WRONG | new, fails | work blocked | `src/modules/vehicles/src/actions.rs:387`, `src/modules/emergency/src/actions.rs:161` |
| 3.30 Somebody whose account is closed cannot be taken off a team | STILL WRONG | fails | work blocked | `src/modules/teams/src/teams.rs:179` |
| 3.28 Three boxes on the event screen want record ids the screen never shows | STILL WRONG | fails | work blocked | `src/modules/company_events/surfaces/event.toml:340`, `:427`, `:455` |
| 3.11 One address that cannot be mailed stops every later cart reminder | STILL WRONG | adapted, fails | work blocked | `src/modules/website/src/cart/settings.rs:62`, `src/modules/website/src/stock_notice.rs:75` |
| 3.29 Removing a photo from an inspection asks for an id not on the screen | STILL WRONG | new, fails | work blocked | `src/modules/inspection/surfaces/one.toml:295`, `src/modules/inspection/src/photos.rs:67` |
| 3.21 Cancelling somebody on the waiting list cancels nothing | STILL WRONG | fails | work blocked | `src/modules/company_events/src/tickets.rs:456` |
| 3.19 A product can be given the address of the cart | STILL WRONG | adapted, fails | work blocked | `src/modules/website/src/shop/manage.rs:299` |
| 3.13 A redirect from an old shop, blog or job address is never followed | STILL WRONG | none (read only) | work blocked | `src/apps/server/src/site/pages.rs:37`, `src/apps/server/src/site/products.rs:6` |
| 3.12 Five hundred wishes for products out of stock hide every wish after them | STILL WRONG | adapted, fails | work blocked | `src/modules/website/src/stock_notice.rs:42` |
| 3.34 After 500 reports with an ended hold, the next never gets its readers back | STILL WRONG | fails | work blocked | `src/modules/inspection/src/retention.rs:281` |
| 3.8 After a failed payment, Pay on the cart page does nothing | FIXED ON MAIN (4eee5ecb) | adapted, passes | work blocked | `src/modules/website/src/cart/carts.rs:265` |
| 3.9 A cart that has an order is never replaced | FIXED ON MAIN (4eee5ecb) | adapted, passes | work blocked | `src/modules/website/src/cart/carts.rs:408` |
| 3.37 A product whose own barcode starts with 21 or 23 cannot be scanned | INTENDED | fails | work blocked | `src/modules/products/src/gs1.rs:231` |
| 3.33 Erasing an employee leaves their name in reports where they took the photos | STILL WRONG | fails | wrong word or picture | `src/modules/inspection/src/retention.rs:225` |
| 3.24 The bell for a vehicle contract opens "no such vehicle" | STILL WRONG | fails | wrong word or picture | `src/modules/vehicles/src/fleet/contracts.rs:213` |
| 3.18 A visitor who leaves statistics off is still recorded | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/website/src/parity.rs:442`, `src/apps/server/src/site/pages.rs:202` |
| 3.16 The product feed gives a lower price than the shop for sizes | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/website/src/feed.rs:54`, `:76` |
| 3.17 Shop, blog, forum and job addresses in the sitemap do not exist | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/website/src/published.rs:103` |
| 3.31 An event that has ended goes on selling tickets | UNCLEAR | fails | wrong word or picture | `src/modules/company_events/src/tickets.rs:48` |
| 3.32 A reminder set for before the event is sent after it | STILL WRONG | fails | wrong word or picture | `src/modules/company_events/src/mails.rs:116` |
| 3.35 Emptying a vehicle's seats or doors keeps the old number | STILL WRONG | fails | wrong word or picture | `src/modules/vehicles/src/model.rs:301`, `:303` |
| 3.6 The review step always pays by transfer and does not name the order | STILL WRONG | adapted, fails | wrong word or picture | `src/modules/website/src/draw/commerce.rs:393` |
| 3.38 An event for a department does not say which one | STILL WRONG | new, fails | wrong word or picture | `src/modules/company_events/src/agenda.rs:96` |

## Notes

Paths without a leading `src/` are inside the module named; W is `src/modules/website`, E is `src/modules/company_events`, I is `src/modules/inspection`.

### 3.1 A sold-out paid ticket still takes the money for a waiting place
Fixed by f928feff: `pay` answers "waiting" before a payment is opened (W `src/tickets.rs:321`). The new test sells the only seat, registers a second visitor and finds one payment and one waiting registration. The README now says "A waiting-list entry opens no payment."

### 3.2 A ticket paid for after fifteen minutes is money with no seat
Fixed by f928feff: the ticket form offers only Demo, which ends in the same request (`src/modules/payment/src/engine.rs:323`), and the server refuses any other provider before a seat is held (W `src/tickets.rs:230`). The test posts transfer, iyzico and PayTR and finds no registration. A late payment opened before the fix is listed for review, which the existing test `a_late_ticket_transfer_stays_for_review_after_a_stop` pins. The other side of this fix: outside a trial no paid ticket can be sold on the event page at all, and the README says so.

### 3.3 Shop terms saved while a customer is paying leave no order
Fixed by 4eee5ecb: the order keeps the acceptance stored when the payment opened and no longer asks the shop's present terms (W `src/cart/checkout.rs:457`). The parts the report only read are fixed too: stock is not asked again once the payment is done, and a code that can no longer be spent does not stop a paid order (same file, `place`).

### 3.4 Signing in while a cart is being paid loses its order
Fixed by 4eee5ecb: `join_carts` leaves a cart alone when it has a payment or an order (W `src/cart/carts.rs:95`). Both directions were run and the paid order is written. The report already said that a plain browser does not reach this.

### 3.5 Card payment cannot be started from the cart or the event page
The card part is fixed by 4eee5ecb and f928feff: the cart no longer offers iyzico, an incomplete card request is refused before the cart is tied up, and the test `the_shop_offers_only_pages_it_can_open` pins it. What remains is the bank transfer. The order is written and the page shows its number, but neither the IBAN, nor the reference, nor the link of the payment's own page: `pay` returns the link and the site uses only `paid.page`, which is empty for a transfer (`src/apps/server/src/site/shop.rs:278`). Since Demo is for a trial, transfer is the method a live shop's cart page has, so every such buyer is left without a place to pay to. The new test shows it.

### 3.6 The review step always pays by transfer and does not name the order
Still so (W `src/draw/commerce.rs:393`): the stored provider is read nowhere and `checkout_step` draws no order line. The harm is smaller than the report suggests. No page links to `/shop/checkout/...`, only a typed address reaches it, and the payment step now offers only Demo and transfer, so the wrong choice is a trial shop's Demo becoming a transfer.

### 3.7 Pressing Pay changes the delivery method to the first in the list
Still so: the option is drawn without `selected` (W `src/draw/commerce.rs:236`) and the site sets the method from every post before it pays (`src/apps/server/src/site/shop.rs`). It needs a second press of the form. One press with everything filled in keeps the chosen method, but any press before that one, such as a coupon or a forgotten box, resets it. The customer then pays another delivery fee than the one the page showed.

### 3.8 After a failed payment, Pay on the cart page does nothing
Fixed by 4eee5ecb: Pay goes through `set_pay_code`, which ignores an empty or unchanged code (W `src/cart/carts.rs:265`). The test fails a Demo payment, posts the untouched box and pays again, and the order is written.

### 3.9 A cart that has an order is never replaced
Fixed by 4eee5ecb: `find` lets go of the visitor or the customer when the cart has an order, and the next visit gets a new cart (W `src/cart/carts.rs:408`). The test buys twice with one cookie. Existing tests pin the customer's side.

### 3.10 One bad line or method turns the whole cart page into "page not found"
Still so for both cases: `priced` refuses the whole cart for one unpublished listing (W `src/cart/pricing.rs:405`), a method without a fee fails at line 66, and the site answers 404 (`src/apps/server/src/site/shop.rs:287`). Any visitor of a published shop can reach it, and no action removes a line. The cart is not deleted: the page opens again if the merchant publishes the product again, and clearing the cookie gives an empty cart.

### 3.11 One address that cannot be mailed stops every later cart reminder
Still so (W `src/cart/settings.rs:62`): three passes sent nothing to the good address behind the bad one. Any visitor can type such an address and ask for offers. The same shape in the back-in-stock notice, which the report only read, was run now and fails too (W `src/stock_notice.rs:75`), but there the address comes from the partner card. Only the reminder mail is lost, no order.

### 3.12 Five hundred wishes for products out of stock hide every wish after them
Still so (W `src/stock_notice.rs:42`): with 500 older wishes two passes sent nothing, with ten the same test passes. It needs 500 open "tell me" wishes from signed-in portal customers for products that stay out of stock, so few shops will meet it.

### 3.13 A redirect from an old shop, blog or job address is never followed
Still so by reading: `redirect_to` is asked only in the router's fallback (`src/apps/server/src/site/pages.rs:37`), and `/shop/{slug}`, `/blog/...` and `/jobs/{slug}` have handlers that answer the 404 page themselves (`src/apps/server/src/site/products.rs:6`). Neither file changed since the report. The help names no limit. No test was run because it would live in the server crate, outside this checker's modules.

### 3.14 What the buyer types on the extra lines is on no order
Still so: the order row has none of the three values. They are not destroyed; they stay on the cart row, where no screen or action shows them. The report misses that the ordinary cart page never asks for these lines: only `/shop/checkout/address` draws them, and nothing links there. So a merchant who switches one on sees no effect at all in the usual path. The three fields are still missing from the cart's personal fields (W `module.toml:94`).

### 3.15 Saving the shop terms screen without typing erases the terms
Still so: the box has no `default` (W `surfaces/shop.toml:38`), and an empty value clears the terms (`save_terms`). Clearing by an empty box is written as meant ("An empty box clears them"); starting the box empty while terms are saved is not. The saved text is shown just above the form, so it can be copied back before the press, not after it.

### 3.16 The product feed gives a lower price than the shop for sizes
Still so: the shop says 40.00 and the feed 25.00 (W `src/feed.rs:54`, `:76`). The file's own comment says the price is "the listing's own", but the README says "The product page shows that price", which is not true for a product with sizes, so this is not taken as intended. It matters only when every size has an extra. No sale happens at the wrong price; the reader of the feed sees a wrong one.

### 3.17 Shop, blog, forum and job addresses in the sitemap do not exist
Still so (W `src/published.rs:103`): 15 of the 24 addresses of a small site are dead. The README promises the language prefixes only for a published page. "Three quarters" is right for the non-page addresses, not for the whole sitemap. The bare addresses are listed beside them and work.

### 3.18 A visitor who leaves statistics off is still recorded
Still so: `choice_of` is read by a test only. The intent is written, contrary to the report's doubt: the schema says "Statistics and marketing are the visitor's choice" (W `schema.surql`, cookie_choice). What is kept is a hash, a two-letter country and the page addresses, and only fallback pages are recorded, not the shop. The bar must be switched on by the merchant first.

### 3.19 A product can be given the address of the cart
Still so: `cart`, `wishes`, `terms` and `compare` were all accepted (W `src/shop/manage.rs:299`). The blog refuses its own reserved words, so the rule is known in the module. The merchant can change the address afterwards; nothing is lost.

### 3.20 Changing a public partner takes it off the site
Still so for the partner and, run now, for the reference as well, which also loses its position (W `src/showcase.rs:71`, `:145`). Rule 17 of `docs/module-contract.md` (line 1694) says that an update writes only the fields the caller named, so this is no longer a question of intent. There is no screen; only a caller of the action meets it.

### 3.21 Cancelling somebody on the waiting list cancels nothing
Still so on main: the update leaves `waiting` out (E `src/tickets.rs:456`), and the cancelled person was later confirmed. Fixed by fix/waiting-list-cancel (fork, not on main): its diff adds `waiting` to the states and moves nobody up. No screen lists or cancels registrations, so this is reached only through the action.

### 3.22 Withdrawing an inspector's authorisation is always refused
Still so: the form sends only the id (I `surfaces/authorisations.toml:73`) and `At` requires a version (I `src/model.rs:158`). Every use of the form by a manager meets it. The test covers the input that the form's declaration gives, not a browser. The table still has no column for a withdrawn one.

### 3.23 Authorising an inspector for a second region takes the first away
Still so (I `src/register.rs:277`): after "Ege" the visit in "Marmara" is refused. The box takes one record and the help says "choose the person, scheme and region", with no word that it replaces. The person can put a region back only by losing the other, so an inspector with two regions cannot be entered from the screen at all. The API can send a list.

### 3.24 The bell for a vehicle contract opens "no such vehicle"
Still so: the bell's record is the contract's id with its day, and the link is the vehicle screen (`src/modules/vehicles/src/fleet/contracts.rs:213`). Every manager who presses that bell meets it. The bell itself names the plate, so the vehicle can be opened from the list; only the shortcut is broken.

### 3.25 What the subcontractor records as returned is never shown to the workshop
Still so: `subcontract_return` is read only by the portal, and `receive` books the full ordered quantity (`src/modules/subcontracting/src/orders.rs:832`, `:891`). The schema says that the answer stands "until the workshop receives the goods", so it is meant for the workshop. The stock becomes wrong only when the person who receives does not count; receiving a smaller quantity is not possible in any case and is a separate decision.

### 3.26 Each press of "send" on a short order asks purchasing again
Still so: two presses left two pending requests of 2 (`src/modules/subcontracting/src/orders.rs:670`). A person at the Send button reaches it, and pressing again is the natural thing to do the next day. A request is only pending and names the order in its note, so somebody in purchasing still has to approve both before the goods are bought twice.

### 3.27 Changing an exhibitor's description wipes the website and the booth
Still so and against rule 17 of the module contract (E `src/exhibit.rs:131`). Today it is mostly an API matter: the form needs the sponsor's record id, which the screen does not show (3.28), so few people get as far as saving it. Repairing 3.28 alone would put this in everybody's way.

### 3.28 Three boxes on the event screen want record ids the screen never shows
Still so (E `surfaces/event.toml:340`, `:427`, `:455`). The booth type was run again, and the sponsor box, which the report only read, was run now: "Northwind" is refused with `no_such_sponsor`. The third box takes the same kind of id by reading. Neither form can be used from the screen.

### 3.29 Removing a photo from an inspection asks for an id not on the screen
Still so, now with a test: the position, the name and the checksum that the table shows are all refused (I `src/photos.rs:67`). It matters until the report is issued; after that a photo stays on purpose.

### 3.30 Somebody whose account is closed cannot be taken off a team
Still so (`src/modules/teams/src/teams.rs:179`). `teams.update` has no member list, so no other action helps. There is a way round that the report does not name: open the account again, take the person off, close it.

### 3.31 An event that has ended goes on selling tickets
The behaviour is as reported, but the rule is written: tickets are on sale while "the event is still open on the board", and "an open end of that window stays open" (E `src/tickets.rs`, comment of `on_sale`). The public list, on the other hand, hides an ended event. A person has to decide whether the event's end closes the sale by itself or only Done and the sale window do. Since f928feff a live shop cannot take money for a ticket here, so today it is mostly free registrations, and only by the event's own address.

### 3.32 A reminder set for before the event is sent after it
Still so (E `src/mails.rs:116`). It needs a person who registers after the event began (3.31) or a schedule added late; the ordinary case is not affected. One wrong mail per person.

### 3.33 Erasing an employee leaves their name in reports where they took the photos
Still so (I `src/retention.rs:225`): the report is matched by the inspector only, while the README counts the photo-taker's name as personal. It needs a visit whose photos and whose finish are by two people. No weight of the list fits: what is wrong is that an approved erasure is not complete, although it is reported as done.

### 3.34 After 500 reports with an ended hold, the next never gets its readers back
Still so (I `src/retention.rs:281`), and with ten reports the same test passes. It needs 500 reports that once had a legal hold and are still kept, so it is rare. Retention readers can still open the PDF, and a new review of that report opens it for the others.

### 3.35 Emptying a vehicle's seats or doors keeps the old number
Still so (`src/modules/vehicles/src/model.rs:301`, `:303`). The web's detail row sends `null` for an emptied box (`src/apps/web/src/components/detail.tsx:432`), which is exactly what the test sends. Typing another number works.

### 3.36 A vehicle contract or an emergency contact cannot be ended or corrected from any screen
Still so: a test that reads both modules' screens finds the two add forms and none of the five later actions. The web client does not name them either. The actions work through the API. Nothing says that the screens are left out on purpose.

### 3.37 A product whose own barcode starts with 21 or 23 cannot be scanned
Intended. The products README says that a code starting 21 or 23, thirteen digits with a correct check digit, "is a weight or a price: the first seven digits are the barcode", and the unit test in `src/modules/products/src/gs1.rs` pins this very code, 2112345001500, as a weight label. What is left is small: the product form accepts such a full code without saying that it can never be scanned.

### 3.38 An event for a department does not say which one
Still so, now with a test (E `src/agenda.rs:96`). The field's own comment promises the department's name, and the list screen lets a person choose a department. The word is missing; who may see the event is not affected.

## Shared causes

- An update that treats "not sent" as "empty": 3.20, 3.27, 3.35, and in effect 3.23. Rule 17 of the module contract covers all four.
- A form that does not start from what is stored: 3.7, 3.15, 3.23, 3.27.
- A screen that asks for, or leaves out, something only the API knows: 3.22 (version), 3.28 and 3.29 (record ids), 3.36 (no form at all). `input = "choice"` with `options_at`, as the teams screen uses it, answers 3.28 and 3.29.
- A pass that takes the first 500 and whose rows never leave the set: 3.12, 3.34. A pass that stops at the first refusal: 3.11, twice.
- A step whose second half was never wired: 3.6 and 3.14 (the four-step checkout, to which nothing links), 3.18 (the cookie choice), 3.25 (the subcontractor's answer).
- Paid carts and tickets, 3.1 to 3.4, 3.8 and 3.9, were repaired together by two commits.

## What the report exaggerated

- 3.6 and 3.14: the checkout steps are not linked from any page, so ordinary visitors do not meet them.
- 3.7: it takes a second press of the form.
- 3.17: "three quarters" is of the shop, blog, forum and job addresses only.
- 3.20, 3.21 and in practice 3.27: only callers of the action, no usable screen.
- 3.24: the vehicle is one search away; only the shortcut fails.
- 3.26: the second request still has to be approved by somebody.
- 3.31: "selling" is nearly only free registration now.
- 3.12 and 3.34: need 500 rows of an unusual kind; the report says so for 3.34.
- 3.37: listed as a finding although the code used in its test is the example pinned in the module's own unit test.

## Not in this table

Nothing.

## Not checked

- 3.13 was read only. The site's handlers around the cart (3.5 to 3.10) were read and not run; the tests call the module functions those handlers call.
- No screen was opened in a browser. 3.22, 3.28, 3.29 and 3.35 rest on the declared forms and on reading the web client.
- The website tests of the report are shortened there, so they were written again after its description. Those of the other modules are the report's own text.
- The website test crate does not compile alone on main: `tests/event_tickets.rs` uses `xlarge_platform::db::stopped_after`, which needs the feature `test-support`, and only a build of more crates switches it on. That one existing test was switched off in the worktree while these were run, and put back.
- Two of the tests are declaration checks, not behaviour: 3.15 (the box has no default) and one half of 3.14.
- The existing test suites were not run. The Turkish and German help and words were not read.
