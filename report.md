# Modules 3: reading report

Modules: company_events, emergency, inspection, products, subcontracting, teams, vehicles, website.

Read at `main` of yerly-tech/xlarge, commit `ded65fa73cc3f01a22df151e1992e71e11c2dc13` (2026-12-30). No product code was changed.

38 findings: 34 have a temporary test that states the right behaviour, was run and fails today; 4 were only read. Each entry says which, and names any part of it that was only read. A few turn on what was intended, and they say so. The temporary tests are quoted here and are not in the repository.

## In short

1. A sold-out paid ticket still takes the money for a place on the waiting list (test run, high)
2. A ticket paid for after fifteen minutes is money with no seat (test run, high)
3. Shop terms saved while a customer is paying leave the paid cart without an order (test run, high)
4. Signing in while a cart is being paid loses its order (test run, high)
5. Card payment cannot be started from the cart or the event page (test run, high)
6. The review step always pays by bank transfer and does not name the order (test run, high)
7. Pressing Pay changes the delivery method to the first in the list (test run, high)
8. After a failed or unfinished payment, Pay on the cart page does nothing (test run, high)
9. A cart that has an order is never replaced, so the same browser or customer cannot buy again (test run, high)
10. One bad line or method turns the whole cart page into "page not found" (test run, high)
11. One address that cannot be mailed stops every later cart reminder (test run, high)
12. Five hundred wishes for products still out of stock hide every wish after them (test run, high)
13. A redirect from an old shop, blog or job address is saved and never followed (read only, high)
14. What the buyer types on the extra lines is on no order (test run, high)
15. Saving the shop terms screen without typing erases the terms (test run, high)
16. The product feed gives a lower price than the shop for a product with sizes (test run, high)
17. Three quarters of the shop, blog, forum and job addresses in the sitemap do not exist (test run, high)
18. A visitor who leaves statistics off is still recorded (test run, medium)
19. A product can be given the address of the cart (test run, high)
20. Changing a public partner takes it off the site when the change does not say "published" (test run, medium)
21. Cancelling somebody on the waiting list cancels nothing, and they are later given a seat (test run, high)
22. Withdrawing an inspector's authorisation from its screen is always refused (test run, high)
23. Authorising an inspector for a second region silently takes the first one away (test run, high)
24. The bell for a vehicle contract opens a screen that says there is no such vehicle (test run, high)
25. What the subcontractor records as returned is never shown to the workshop (test run, high)
26. Each press of "send" on a short order asks purchasing for the same goods again (test run, high)
27. Changing an exhibitor's description wipes the website and the booth (test run, high)
28. Three boxes on the event screen want record ids that the screen never shows (test run, high)
29. Removing a photo from an inspection asks for an id that is not on the screen (read only, high)
30. Somebody whose account is closed cannot be taken off a team (test run, high)
31. An event that has ended goes on selling tickets until somebody marks it done (test run, high)
32. A reminder set for before the event is sent after it (test run, high)
33. Erasing an employee leaves their name in reports where they only took the photos (test run, high)
34. After 500 reports with an ended hold, the next one never gets its readers back (test run, high)
35. Emptying a vehicle's seats or doors is answered as saved and keeps the old number (test run, high)
36. A vehicle contract cannot be ended or corrected, nor an emergency contact, from any screen (read only, high)
37. A product whose own 13-digit barcode starts with 21 or 23 cannot be found by scanning it (test run, medium)
38. An event for a department does not say which one (read only, high)

## Findings: website

The tests below were written for this reading, assert the right behaviour and fail today. A control test, in which a payment sent to the provider becomes the order when nothing changes in between, passes.

### 1. A sold-out paid ticket still takes the money for a place on the waiting list

- **Where:** `src/modules/website/src/tickets.rs:279`
- **What happens:** the last seat of a paid ticket is gone. The next visitor registers and is written as `waiting`. The code does not look at that state: it opens a payment and collects it. The money is taken, confirming the place then fails, and the visitor reads an unexplained `company_events.not_pending_payment`.
- **Code:**
```rust
    let row = register(ctx.handle(), input).await?;
    let currency = currency_of(ctx).await?;
    let attempt = xlarge_module_payment::published::begin(
```
- **Tried to refute:** `register` answers `waiting` when the seats are full, for a paid ticket too (`company_events/src/tickets.rs`). `on_sale` still offers the full ticket. The existing test covers this with a bank transfer only, where nothing is collected. If a seat is freed later the minute job can confirm the place; until then, and if none is freed, the person has paid for nothing.
- **Fix size:** small. Answer `waiting` before a payment is opened, and ask for the money when a seat is given.
- **Proof:** RUN
```rust
assert!(sign_up(&ctx, &event, &ticket, "ada").await?.ticket_href.is_some()); // one seat
let late = sign_up(&ctx, &event, &ticket, "bea").await;
// ... the state of bea's payment_transaction
assert!(!paid.contains(&"done".to_string()), ...);
```
`registration waiting, payment ["done"], the visitor reads Err("company_events.not_pending_payment")`
- **Confidence:** high

### 2. A ticket paid for after fifteen minutes is money with no seat

- **Where:** `src/modules/website/src/tickets.rs:252`, `HOLD` at line 20
- **What happens:** a visitor goes to the payment page and finishes after the hold has run out. The minute job has cancelled the registration but left the payment open, so the money is still taken. No later pass looks at that registration. A bank transfer is offered on the same form and will nearly always need more than fifteen minutes, so its seat is lost before the money can arrive.
- **Code:**
```rust
        xlarge_module_company_events::published::cancel(ctx.handle(), &row.id).await?;
        freed += 1;
```
- **Tried to refute:** `pending_before` reads only `pending_payment` rows, and `confirm` refuses a cancelled one. The payment is not closed or marked when the seat is freed.
- **Fix size:** medium. Close the open payment with the seat, give a transfer a longer hold, and restore the seat or report a payment that arrives late.
- **Proof:** RUN, with the demonstration provider standing in for the payment page
```rust
assert_eq!(page::release_before(&ctx, later).await?, 1);
let taken = engine::collect(&ctx, &attempt.id).await;
page::release_before(&ctx, later).await?;
assert!(!(payment == "done" && seat == "cancelled"), ...);
```
`payment done, seat cancelled, collect ok true`
- **Confidence:** high

### 3. Shop terms saved while a customer is paying leave the paid cart without an order

- **Where:** `src/modules/website/src/cart/checkout.rs:396`
- **What happens:** the shop has no terms. A customer goes to the payment page. The merchant saves terms. The customer pays. The order is refused with `website.cart.terms`, by the minute job and when the customer presses Pay again. The money is taken and there is no order until the terms are cleared.
- **Code:**
```rust
    let required = published_terms(ctx.handle()).await?.is_some();
    if required && cart.terms_accepted_at.is_none() {
        return Err(AppError::new("website.cart.terms"));
    }
```
- **Tried to refute:** a price change in the same window was fixed by storing the quote with the payment. This check still reads the shop as it is now. `pay` goes straight to `place` when the payment is done, so ticking the box does not help. By reading only: the same function asks the stock again (`enough`, line 358) and the coupon again (`frozen_bill`, line 369) after the money is taken, so a size that sold out or a code that was used or switched off in between ends the same way.
- **Fix size:** small for the terms: decide what is required when the payment opens and keep it with the quote. Medium for all three.
- **Proof:** RUN
```rust
sent_to_the_provider(&handle, &ctx, &cart_id).await?;
cart::save_terms(&handle, "New terms.").await?;
let order = cart::settle(&ctx, &cart_id).await;
assert!(order.is_ok(), ...);
```
`paid and no order: Some("website.cart.terms")`
- **Confidence:** high

### 4. Signing in while a cart is being paid loses its order

- **Where:** `src/modules/website/src/cart/carts.rs:478`
- **What happens:** joining a visitor's cart to a customer's looks at neither cart's payment. (1) The customer's cart is being paid and the visitor's lines are poured in: the new line has no stored price, so the whole quote is dropped, the total no longer matches the payment and the order is refused. (2) The visitor's cart is being paid: it is deleted, and its payment points at nothing. Lines poured into a cart that already has an order are lost the same way.
- **Code:**
```rust
    for line in moved {
        let chosen = resolve_variant(handle, &line.listing, line.variant.as_deref()).await?;
        put_line(handle, into, &line.listing, &chosen, line.qty).await?;
    }
```
- **Tried to refute:** adding a line, changing the method and changing the code all refuse a cart with a payment; `merge` and `pour` do not. How often it happens is limited: the site reads the customer from an `Authorization` header or a `session` field, and the cart's own forms carry neither, so a plain browser does not reach it today.
- **Fix size:** small. Leave a cart that has a payment or an order alone and join only open ones.
- **Proof:** RUN, both ways
```rust
sent_to_the_provider(&handle, &ctx, &paying).await?;
cart::merge(&handle, &second, "ada", at()).await?;   // (2): merge(&visitor, "ada")
assert!(cart::settle(&ctx, &paying).await.is_ok(), ...);
```
(1) `paid and no order: Some("website.cart.too_much")`; (2) `paid and no order: Some("website.not_found")`
- **Confidence:** high in the code, medium that people meet it today

### 5. Card payment cannot be started from the cart or the event page

- **Where:** `src/modules/website/src/draw/commerce.rs:271`, `src/modules/website/src/draw/events.rs:285`
- **What happens:** the visitor picks iyzico and presses Pay. The page has no box for the payer's surname, identity number and address, so the site has no payer, never asks for the card page and says nothing. The cart is now tied to an open payment and refuses changes. On an event the seat is lost after fifteen minutes. With a transfer, the order is written but the IBAN and the reference to write are never shown.
- **Code:**
```rust
                                option value="demo" { "Demo" }
                                option value="transfer" { "Transfer" }
                                option value="iyzico" { "iyzico" }
```
- **Tried to refute:** `iyzico_payer` in `src/apps/server/src/site/shop.rs:441` returns nothing without `payer_name`, and `pay` then skips the card page. The booth and course pages do have these boxes, and the booth page shows the IBAN and reference. The payment's link is returned by `pay` but the site does not use it.
- **Fix size:** medium. Add the boxes the booth page has, refuse iyzico without them, and show the transfer's IBAN and reference.
- **Proof:** RUN
```rust
let html = cart::html("default", "en", &view, None, None);
let missing: Vec<&str> = ["payer_name", "payer_surname", /* ... */ "payer_zip"]
    .into_iter().filter(|name| !html.contains(&format!("name=\"{name}\""))).collect();
assert!(missing.is_empty(), "the page has no box for {missing:?}");
```
`the page has no box for ["payer_name", "payer_surname", "payer_email", "identity_number", "payer_address", "payer_city", "payer_country", "payer_zip"]`
The event page and the transfer were only read.
- **Confidence:** high

### 6. The review step always pays by bank transfer and does not name the order

- **Where:** `src/modules/website/src/draw/commerce.rs:376`
- **What happens:** in the four-step checkout the visitor chooses a provider on the payment step. The choice is stored, and nothing reads it: the review page posts `transfer` whatever was chosen. After Pay the same review page comes back without the order number, so the visitor cannot tell that the order was placed.
- **Code:**
```rust
                                input type="hidden" name="provider" value="transfer";
                                p { button type="submit" { (word(language, "website.cart.pay")) } }
```
- **Tried to refute:** `chosen_provider` is written at `cart/checkout.rs:44` and read nowhere. The schema says "The provider chosen on the payment step, paid on the review step." `checkout_step` draws neither `page.order` nor `page.page_url`. No page links to these steps, so a visitor needs the address; the browser test walks them.
- **Fix size:** small. Read the stored provider and draw the order line.
- **Proof:** RUN
```rust
cart::set_provider(&handle, &cart_id, "iyzico", at()).await?;
view.step = Some("review".into());
view.order = Some("ORDER1".into());
assert!(named && !transfer, ...);
```
`order named: false, pays by transfer: true`
- **Confidence:** high

### 7. Pressing Pay changes the delivery method to the first in the list

- **Where:** `src/modules/website/src/draw/commerce.rs:220`
- **What happens:** the visitor chooses Express at 90.00 and the page shows that total. The method box does not remember it: it shows the first method again. The next press of the same form, for a coupon or to pay, sends that first method. The customer pays for, and gets, a delivery they did not choose.
- **Code:**
```rust
                                select name="method" {
                                    @for (id, name) in &page.methods {
                                        option value=(id) { (name) }
```
- **Tried to refute:** the server sets the method from every post before it pays (`site/shop.rs`). `CartView` does not carry the chosen method, so the page cannot mark it.
- **Fix size:** small. Carry the method in the view and mark its option.
- **Proof:** RUN
```rust
cart::set_method(&handle, &cart_id, &express, at()).await?;
assert_eq!(view.delivery_kurus, Some(9000));
assert!(select.contains("selected"), "nothing is selected: {select}");
```
`nothing is selected: <select name="method"><option value="...">Courier</option><option value="...">Express</option>`
- **Confidence:** high

### 8. After a failed or unfinished payment, Pay on the cart page does nothing

- **Where:** `src/apps/server/src/site/shop.rs:255`, `src/modules/website/src/cart/carts.rs:220`
- **What happens:** a payment fails. The visitor presses Pay again. The form always sends the coupon box, even empty; a cart with a payment refuses any coupon; the site takes that as a refused coupon and skips the payment. The visitor reads "This cart already has an order." and can neither pay nor change the cart. A cart that is paid but has no order yet cannot be finished from this page either.
- **Code:**
```rust
    if !hold_payment
        && !coupon_refused
        && let Some(provider) = text_field(&fields, "provider")
```
- **Tried to refute:** `pay` itself releases a failed payment and starts again, and a test covers that, but the page never reaches it. A test does say that a *new* code is refused at this point; sending back the same code is not a change. The review step has no coupon box and is not affected.
- **Fix size:** small. Treat an unchanged code as no change.
- **Proof:** RUN for the module's half; that the site then skips the payment was read
```rust
assert_eq!(failed.state, "failed");
let posted = cart::set_code(&handle, &cart_id, "", 2, at()).await; // what the page sends untouched
assert!(posted.is_ok(), ...);
```
`pay is skipped: Some("website.cart.closed")`
- **Confidence:** high

### 9. A cart that has an order is never replaced, so the same browser or customer cannot buy again

- **Where:** `src/modules/website/src/cart/carts.rs:38`, refusal at line 125
- **What happens:** the visitor orders, goes back to the shop and adds something. The cookie still names the ordered cart, and the answer is "This cart already has an order." A visitor is stuck until the browser drops the cookie. A customer's cart is theirs for good, so a customer whose session reaches the cart can order once ever.
- **Code:**
```rust
    if cart.order_id.is_some() || cart.payment.is_some() {
        return Err(AppError::new("website.cart.closed"));
    }
```
- **Tried to refute:** `find` does not ask whether the cart has an order, `remember_order` does not let go of the visitor or the customer, and the site sends the same cookie back after the order.
- **Fix size:** small to medium. Give a new cart when the found one has an order; both unique indexes need the old one to let go.
- **Proof:** RUN
```rust
assert!(cart::pay(&ctx, &first, ask("demo", None)).await?.order.is_some());
let next = cart::open(&handle, &visitor, None, at()).await?;
let added = cart::add(&handle, &next, &flask, 1, at()).await;
assert!(added.is_ok(), ...);
```
`second purchase refused: Some("website.cart.closed")`
- **Confidence:** high

### 10. One bad line or method turns the whole cart page into "page not found"

- **Where:** `src/modules/website/src/cart/pricing.rs:380` and `:52`, `src/apps/server/src/site/shop.rs:283`
- **What happens:** a product in the cart is taken down, or the chosen delivery method has no fee for this weight. Pricing fails and the site answers 404. The visitor loses the rest of the cart as well: there is no way to remove a line or lower a quantity, and the box to choose another method is on the page that no longer opens.
- **Code:**
```rust
        if !row.published || row.archived {
            return Err(AppError::not_found("website.not_found"));
        }
```
- **Tried to refute:** a coupon that stops working is handled: the page opens and says why. Lines and methods have no such handling, and no function takes a line out. `set_method` accepts a method without checking that it has a fee.
- **Fix size:** medium. Show such a line as not for sale and leave it out of the total, say why a method does not fit, and add a way to remove a line.
- **Proof:** RUN, both cases
```rust
let view = cart::preview(&handle, &cart_id, "TRY").await;
assert!(view.is_ok(), ...);
```
`the cart page is a 404: Some("website.not_found")` and `the cart page is a 404: Some("website.delivery.no_fee")`
- **Confidence:** high

### 11. One address that cannot be mailed stops every later cart reminder

- **Where:** `src/modules/website/src/cart/settings.rs:63`; the same shape at `src/modules/website/src/stock_notice.rs:75`
- **What happens:** a visitor types `ada.@example.com`. The cart accepts it, the mail queue refuses it, and the pass ends there. That cart stays first in line, so every hourly pass stops at it and nobody after it is reminded.
- **Code:**
```rust
        {
            release_reminder(ctx, &cart.id).await?;
            return Err(err);
        }
```
- **Tried to refute:** the cart's own check (`email_of`, `carts.rs:571`) only looks for an `@` and no spaces; the queue parses the address strictly. Nothing marks or skips the cart. The job does show the error. The paid-cart pass was written to go on after a refusal; this one was not.
- **Fix size:** small. Go on with the next cart and report the first refusal at the end, and check the address as the queue does.
- **Proof:** RUN
```rust
// two carts left long ago: "ada.@example.com", then "bea@example.com"
for _ in 0..3 { codes.push(cart::remind(&ctx).await.map_err(|err| err.code)); }
assert_eq!(sent, ["bea@example.com"], "three passes: {codes:?}");
```
`three passes: [Err("field.not_an_email"), Err("field.not_an_email"), Err("field.not_an_email")]`, `left: []`. The back-in-stock notice was only read.
- **Confidence:** high

### 12. Five hundred wishes for products still out of stock hide every wish after them

- **Where:** `src/modules/website/src/stock_notice.rs:42`
- **What happens:** the hourly pass takes the 500 oldest unanswered wishes and only then asks the shelves. A wish for a product that never returns stays among them. Once there are 500, later customers are never told, even when their product is back, and nothing says so.
- **Code:**
```rust
             WHERE notify = true AND told_on = NONE
               AND listing.published = true AND listing.archived = false
             ORDER BY created_at
             LIMIT 500",
```
- **Tried to refute:** there is no cursor and no turn-taking, and a wish leaves the set only when its mail is sent.
- **Fix size:** small. Ask per product which are on hand first, or page through all of them.
- **Proof:** RUN
```rust
// 500 wishes for a product with no stock, then one for a product with 3 on hand
assert_eq!(sent.iter().sum::<usize>(), 1, "two passes sent {sent:?}");
```
`assertion left == right failed: two passes sent [0, 0]`
- **Confidence:** high

### 13. A redirect from an old shop, blog or job address is saved and never followed

- **Where:** `src/apps/server/src/site/pages.rs:37`, `src/apps/server/src/site/products.rs:6`
- **What happens:** the merchant changes a product's address and adds a redirect from `/shop/old` to `/shop/new`. The screen says it is saved. Visitors to `/shop/old` still get the 404 page.
- **Code:**
```rust
    if method == Method::GET
        && let Some(hop) = redirect_to(&api, tenant.as_ref(), uri.path()).await
```
- **Tried to refute:** redirects are asked about only in the router's fallback. `/shop/{slug}`, `/blog/{blog}/{post}`, `/jobs/{slug}`, `/partners/{slug}` and the others have their own handlers, which answer the 404 page themselves. The form accepts any path starting with a slash, and the help sets no limit. The existing test uses only top-level addresses.
- **Fix size:** small to medium. Ask for a redirect wherever the site is about to answer 404 to a GET.
- **Proof:** read only, no test was run: the routes are in the server, which was not built for this reading
- **Confidence:** high

### 14. What the buyer types on the extra lines is on no order

- **Where:** `src/modules/website/src/cart/checkout.rs:76`
- **What happens:** the merchant turns on Phone, Company or Note under Shop terms. The buyer fills them in. They stay on the cart: the order does not have them, and no screen or action reads them there. The three fields are also missing from the cart's list of personal fields (`module.toml:94`), so clearing a person's data leaves the phone number.
- **Code:**
```rust
            "UPDATE type::record('shop_cart', $id) SET extra_phone = $phone, \
             extra_company = $company, extra_note = $note, \
```
- **Tried to refute:** the three names are found only in this write, the schema and the form. By reading: no website action lists shop orders either, and a pickup point is shown only on a sales order, while the number a shop buyer is given is a shop order's.
- **Fix size:** medium. Copy them to the order, show the order to the merchant, and add them to the personal fields.
- **Proof:** RUN
```rust
cart::set_extras(&handle, &cart_id, "05550001122", "Acme", "Ring twice", at()).await?;
cart::pay(&ctx, &cart_id, ask("demo", None)).await?;
assert!(orders[0].to_string().contains("05550001122"), "{}", orders[0]);
```
The failure prints the whole order row; it has the address, the e-mail and the totals, and no phone, company or note. The personal-fields part was only read.
- **Confidence:** high

### 15. Saving the shop terms screen without typing erases the terms

- **Where:** `src/modules/website/surfaces/shop.toml:35`
- **What happens:** the box opens empty although terms are saved. Pressing Save without typing clears them, and checkout stops asking for them. To correct one word the merchant must type the whole text again, in a box of one line, which drops the line breaks.
- **Code:**
```toml
field = "terms"
label = "website.shop.terms_label"
input = "text"
```
- **Tried to refute:** the saved text is shown above the form, and the comment says an empty box clears the terms on purpose. But the box starts empty: a form box takes its first value from `default`, other screens use a path there, and this one has none. The kind for several lines is `note`. The form also does not show which extra lines are on.
- **Fix size:** small. `default = "/shop/terms"` and `input = "note"`.
- **Proof:** RUN for the screen's declaration; the clearing was read in `TermsSave` and `save_terms`
```rust
assert_eq!(field["default"], "/shop/terms", "{field}");
assert_eq!(field["input"], "note", "{field}");
```
`left: Null, right: "/shop/terms"`
- **Confidence:** high

### 16. The product feed gives a lower price than the shop for a product with sizes

- **Where:** `src/modules/website/src/feed.rs:54` and `:76`
- **What happens:** a listing costs 25.00 and its only size adds 15.00. The shop says "From 40.00". The feed says 25.00, a price nobody can choose on the product page. A feed's reader compares the two.
- **Code:**
```rust
        tag(&mut body, "g:price", &tender.text(price));
```
- **Tried to refute:** the shop list uses `shown_price`, which adds the size's extra; the feed uses the listing's own number. The feed test covers only products without sizes.
- **Fix size:** small. Use `shown_price`.
- **Proof:** RUN
```rust
assert_eq!(shown.kurus, 4000);
assert!(csv.contains(&tender.text(shown.kurus)), "{csv}");
```
`FLASK,Glass flask,Glass flask,https://acme.test/shop/flask,,in_stock,25.00 TRY`
- **Confidence:** high

### 17. Three quarters of the shop, blog, forum and job addresses in the sitemap do not exist

- **Where:** `src/modules/website/src/published.rs:103`
- **What happens:** the sitemap and `robots.txt` name `/en/shop/flask`, `/tr/blog` and so on. Only stored pages are read under a language; these addresses are 404. The sitemap's addresses also have no host, which the sitemap format asks for.
- **Code:**
```rust
    let mut both = paths.clone();
    both.extend(prefixed(&paths));
```
- **Tried to refute:** the router has no language-prefixed shop, blog, forum or job route, and its fallback finds only pages. The README promises the prefixes for a published page.
- **Fix size:** small. Prefix only the pages, and write whole addresses.
- **Proof:** RUN
```rust
if published::language_of(&path).is_some() && published::shown(&handle, &path).await?.is_none() {
    dead.push(path);
}
assert!(dead.is_empty(), "{dead:?}");
```
`["/en/shop", "/tr/shop", "/de/shop", "/en/shop/flask", "/tr/shop/flask", ...]`. The missing host was read.
- **Confidence:** high

### 18. A visitor who leaves statistics off is still recorded

- **Where:** `src/modules/website/src/parity.rs:442`, called at `src/apps/server/src/site/pages.rs:202`
- **What happens:** the cookies bar asks about statistics. The visitor leaves the box empty and saves. The answer is stored, and every page they open afterwards still goes on the Visitors screen, under a cookie that lasts a year.
- **Code:**
```rust
pub async fn note_visit(
    handle: &Handle,
    token: &str,
    path: &str,
```
- **Tried to refute:** `choice_of` reads the answer and only a test calls it. The comments say the choice loads nothing from outside, which is true, but the site's own record is a statistic too and the bar does not say it is always on.
- **Fix size:** small. Ask `choice_of` before recording when the bar is on.
- **Proof:** RUN
```rust
parity::record_choice(&handle, &token, false, false).await?;
parity::note_visit(&handle, &token, "/about", Some("TR")).await?;
assert!(seen.rows.is_empty(), "{:?}", seen.rows);
```
`[VisitorRow { id: "...", country: Some("TR"), pages: "/about" }]`
- **Confidence:** medium: the code is clear, the intent is not written down

### 19. A product can be given the address of the cart

- **Where:** `src/modules/website/src/shop/manage.rs:299`
- **What happens:** a listing with the address `cart`, `wishes`, `terms` or `compare` is accepted and published. Its link in the shop opens the cart, the wishlist, the terms or the comparison, never the product.
- **Code:**
```rust
fn shop_slug(raw: &str) -> Result<String> {
    let slug = raw.trim().to_ascii_lowercase();
```
- **Tried to refute:** the blog refuses `feed` and `atom` with `website.reserved_slug` for this reason. The shop has no such list, and the fixed routes win over `/shop/{slug}`.
- **Fix size:** small
- **Proof:** RUN
```rust
let made = published_listing(&handle, &sku, "Thing", slug, 2500).await;
assert!(made.is_err(), "/shop/{slug} was given to a product");
```
`/shop/cart was given to a product`
- **Confidence:** high

### 20. Changing a public partner takes it off the site when the change does not say "published"

- **Where:** `src/modules/website/src/showcase.rs:71`, references at line 145
- **What happens:** a caller of `website.save_partner` corrects the name of a published partner. Whatever the call does not mention is wiped: the partner is unpublished and its description, website and logo are cleared. A reference also loses its place in the order.
- **Code:**
```rust
    let published = input.published.unwrap_or(false);
```
- **Tried to refute:** the input separates "not mentioned" from "cleared" (`wire::mentioned`), and every other change in this module keeps what is not mentioned. Here both are treated as cleared. There is no screen for this yet, so only callers of the action meet it.
- **Fix size:** small
- **Proof:** RUN
```rust
assert!(changed.published && changed.description.is_some(), ...);
```
`published false, description None`
- **Confidence:** medium: a full replacement could be meant, but nothing says so

## Findings: company_events, emergency, inspection, products, subcontracting, teams, vehicles

### 21. Cancelling somebody on the waiting list cancels nothing, and they are later given a seat

- **Where:** `src/modules/company_events/src/tickets.rs:442` (`cancel`), the `WHERE` at `:456`
- **What happens:** The guard lets a `waiting` registration through, but the update only touches `pending_payment` and `confirmed`. The call answers without an error, the person stays `waiting`, and the next seat that comes free is given to them although they were cancelled.
- **Code:**
```rust
LET $freed = (UPDATE type::record('event_registration', $id) SET
    state = 'cancelled', cancelled_at = <datetime>$now
    WHERE state IN ['pending_payment', 'confirmed'] RETURN VALUE id);
```
- **Tried to refute:** The README says "A waiting person who leaves frees no seat", and the doc comment says the same; both are about the seat, not about staying on the list. An existing test cancels a waiting person but never looks at their state. No other action takes a waiting person off.
- **Fix size:** small. Cancel `waiting` too, and promote the next person only when the state before was not `waiting`.
- **Proof:** RUN, fails today:
```text
assertion `left == right` failed: Ben was cancelled before a seat came free
  left: "confirmed"
 right: "cancelled"
```
```rust
// src/modules/company_events/tests/tickets.rs
#[tokio::test]
async fn tmp_3b_a_cancelled_waiting_person_leaves_the_list() -> Result<()> {
    let db = fresh().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let event = an_event(&manager, "Open day").await?;
    let free = tickets::create_ticket_type(&manager, &event, a_ticket("Solo", 0, 1)).await?;
    let first =
        tickets::register(&handle, a_registration(&free.id, "Ada", "ada@example.com")).await?;
    let queued =
        tickets::register(&handle, a_registration(&free.id, "Ben", "ben@example.com")).await?;
    assert_eq!(queued.state, "waiting");
    tickets::cancel_for(&manager, &queued.id).await?;
    tickets::cancel_for(&manager, &first.id).await?;
    let ben = tickets::registration(&handle, &queued.id).await?;
    assert_eq!(ben.state, "cancelled", "Ben was cancelled before a seat came free");
    Ok(())
}
```

- **Confidence:** high

### 22. Withdrawing an inspector's authorisation from its screen is always refused

- **Where:** `src/modules/inspection/surfaces/authorisations.toml:73` (form `withdraw`), `src/modules/inspection/src/model.rs:158` (`At`)
- **What happens:** The form has one box, `id`, and names no `version` path, so only `id` is sent. `inspection.withdraw` reads `At`, whose `version` is required, so the press is refused for a missing field. The table on the same screen also has no `withdrawn` column, so a withdrawn authorisation (withdrawn through the API) looks like one in force.
- **Code:**
```rust
pub struct At {
    pub id: String,
    pub version: i64,
}
```
- **Tried to refute:** The web form adds a version only when the form has a `version` path (`src/apps/web/src/components/form.tsx`); this one has none, and the record picker sends only its `value`, the id. The other forms of the module that need a version do name the path.
- **Fix size:** small. Make the version optional here (or read the row's own), and show `withdrawn` in the table.
- **Proof:** RUN, fails today:
```text
all the form sends is the id: Some(Error("missing field `version`", line: 0, column: 0))
```
```rust
// src/modules/inspection/tests/rules.rs
#[tokio::test]
async fn tmp_3b_the_withdraw_form_withdraws() -> Result<()> {
    let world = ready().await?;
    authorise(&world, &world.card_a, &world.lifting, &world.marmara).await?;
    let listed = register::authorisations(&world.owner, Page::default()).await?;
    // The form has one box, `id`, and names no version path.
    let sent = serde_json::from_value::<At>(json!({ "id": listed.rows[0].id }));
    assert!(sent.is_ok(), "all the form sends is the id: {:?}", sent.err());
    Ok(())
}
```
The test covers the input only; the screen itself was read, not opened in a browser.
- **Confidence:** high

### 23. Authorising an inspector for a second region silently takes the first one away

- **Where:** `src/modules/inspection/src/register.rs:277` (`authorise`), `src/modules/inspection/surfaces/authorisations.toml:53`
- **What happens:** The form offers one region at a time (`input = "record"`). For an inspector and scheme that already have an authorisation, the action replaces the whole list of regions. Someone who adds "Ege" to an inspector who has "Marmara" removes Marmara, with no message, and the inspector is then refused there.
- **Code:**
```rust
regions = array::map($regions, |$region| type::record('inspection_region', $region)),
basis = $basis ?? NONE, withdrawn = false,
```
- **Tried to refute:** Replacing is a fair contract for an API caller that sends the full list, but the screen cannot send more than one region and shows no warning. The basis typed the first time is cleared in the same way when the box is left empty.
- **Fix size:** small to medium. A box that takes several regions and starts from the stored ones, or add the region to the list.
- **Proof:** RUN, fails today:
```text
authorised for Marmara first: Some(AppError { code: "inspection.outside_region", params: {}, field: Some("region"), status: 400 })
```
```rust
// src/modules/inspection/tests/rules.rs
#[tokio::test]
async fn tmp_3b_a_second_region_keeps_the_first() -> Result<()> {
    let world = ready().await?;
    // The form has one region box: what it sends, twice.
    for region in [&world.marmara, &world.ege] {
        let sent = serde_json::from_value(
            json!({ "employee": world.card_a, "scheme": world.lifting, "regions": region }),
        )
        .expect("what the form sends");
        register::authorise(&world.owner, sent).await?;
    }
    let given = visits::plan(
        &world.owner,
        planned(&world, &world.marmara, &world.lifting, Some(&world.card_a)),
    )
    .await;
    assert!(given.is_ok(), "authorised for Marmara first: {:?}", given.err());
    Ok(())
}
```

- **Confidence:** high

### 24. The bell for a vehicle contract opens a screen that says there is no such vehicle

- **Where:** `src/modules/vehicles/src/fleet/contracts.rs:205` and `:213` (`contract_rule`)
- **What happens:** The alert row's `id` is the contract's id with its end day. A bell hands that `id` to the linked screen as the record it is about. The link is the vehicle screen, so pressing the bell asks for a vehicle named `<contract>@<day>` and is refused.
- **Code:**
```rust
query: "SELECT string::concat(record::id(id), '@', end_day) AS id, \
        vehicle.plate AS plate, kind, end_day AS due \
...
link: Some("screen:vehicles.vehicle".into()),
```
- **Tried to refute:** `notify.open` sends `about: { id: notice.about }` for every `screen:` link (`src/platform/src/actions/notices.rs:228`), and `about` is the row's `id` (`src/platform/src/notify/rules.rs:383`). Nothing strips the part after `@`. The end day is in the id on purpose, so that a new date rings again. The module's inspection alert links to the list and does not have the problem.
- **Fix size:** small. Link to the list, as the inspection alert does.
- **Proof:** RUN, fails today:
```text
about 01MB4EGCNVZWXKJHKW1MQ4BZV4@2026-12-01: Some(AppError { code: "vehicles.no_such_vehicle", ... status: 404 })
```
```rust
// src/modules/vehicles/tests/rules.rs
#[tokio::test]
async fn tmp_3b_a_contract_s_bell_opens_its_vehicle() -> Result<()> {
    let (_db, handle, manager) = on("2026-11-17").await?;
    let van = a_van(&manager, "34 CD 456").await?;
    fleet::add_contract(
        &manager,
        serde_json::from_value(serde_json::json!({
            "id": van.listed.row.id, "kind": "kasko", "provider": "Insurer",
            "startDay": "2025-12-01", "endDay": "2026-12-01", "amount": "100",
        }))
        .expect("a contract"),
    )
    .await?;
    xlarge_platform::notify::evaluate(&manager).await?;
    let mut found = handle
        .conn()
        .query(
            "SELECT link, about FROM notification
             WHERE code = 'vehicles.alert.contract_due'",
        )
        .await
        .map_err(AppError::from)?;
    let told: Vec<serde_json::Value> = found.take(0).map_err(AppError::from)?;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0]["link"], "screen:vehicles.vehicle");
    // What `notify.open` hands the screen as its record.
    let about = told[0]["about"].as_str().expect("about");
    let opened = fleet::vehicle(&manager, about).await;
    assert!(opened.is_ok(), "about {about}: {:?}", opened.err());
    Ok(())
}
```

- **Confidence:** high

### 25. What the subcontractor records as returned is never shown to the workshop

- **Where:** `src/modules/subcontracting/src/model.rs:100` (`Order`), `src/modules/subcontracting/src/orders.rs:832` (`receive`)
- **What happens:** A subcontractor records through the portal how many came back, which batch, and a note. The row is kept, but only the portal reads it. The workshop's order carries nothing of it, no screen or list shows it, and `receive` books the full ordered quantity. If 7 of 10 come back, the workshop is not told.
- **Code:**
```rust
    pub fee_total: Decimal,
    pub draft: bool,
    pub sent: bool,
    pub received: bool,
}
```
- **Tried to refute:** `subcontract_return` is read only in `src/portal.rs`; there is no other reader in the module and no notice is raised. The schema's own comment says a second answer replaces the first "until the workshop receives the goods", so it is meant for the workshop.
- **Fix size:** medium. Show the answer on the order first; receiving a smaller quantity is a separate decision.
- **Proof:** RUN, fails today:
```text
assertion `left == right` failed: the workshop's order: {...}
  left: Null
 right: String("7")
```
```rust
// src/modules/subcontracting/tests/rules.rs
#[tokio::test]
async fn tmp_3b_the_workshop_reads_what_came_back() -> Result<()> {
    let shop = shop().await?;
    let order = an_order(&shop, "10").await?;
    let sent = orders::send(&shop.owner, at(&order)).await?;
    let theirs = tmp_3b_painter(&shop).await?;
    portal::record_return(
        &theirs,
        RecordingReturn {
            id: sent.row.id.clone(),
            qty: d("7"),
            lot: None,
            note: Some("Three spoiled".into()),
        },
    )
    .await?;
    let read = serde_json::to_value(orders::order(&shop.owner, &sent.row.id).await?)
        .expect("an answer");
    assert_eq!(read["returned"]["qty"], json!("7"), "the workshop's order: {read}");
    Ok(())
}

async fn tmp_3b_painter(shop: &Shop) -> Result<Ctx> {
    let issued = portal::issue(
        &shop.owner,
        ForSubcontractor {
            subcontractor: shop.painter.clone(),
        },
    )
    .await?;
    let opened = portal::open(
        &shop.handle,
        Opening {
            link: issued.secret_link,
        },
    )
    .await?;
    let token = opened.session["token"].as_str().expect("a token");
    Ctx::open(&shop.db, &Store::in_memory(), "acme", token).await
}
```
The field name `returned` is this test's choice; the portal's answer uses it.
- **Confidence:** high

### 26. Each press of "send" on a short order asks purchasing for the same goods again

- **Where:** `src/modules/subcontracting/src/orders.rs:668` (`send`)
- **What happens:** When the shelf is short, a material request is raised for each missing part and the order stays a draft. Nothing remembers that. Pressing again, or trying the next day before the goods arrive, raises the full missing quantity again, and purchasing may buy it twice.
- **Code:**
```rust
for (sku, missing) in short {
    xlarge_module_purchase::published::raise_request(
        ctx,
        &sku,
        missing,
```
- **Tried to refute:** The version does not move, so the second press is not stale. `raise_request` does not look for an open request with the same note. The comment above the code explains why a request is raised, not that it may be repeated.
- **Fix size:** small to medium. Look for this order's open request first, or remember it on the order.
- **Proof:** RUN, fails today:
```text
assertion `left == right` failed: 2 of A are missing
  left: [2, 2]
 right: [2]
```
```rust
// src/modules/subcontracting/tests/rules.rs
#[tokio::test]
async fn tmp_3b_pressing_send_twice_asks_for_the_goods_once() -> Result<()> {
    let shop = shop().await?;
    let order = an_order(&shop, "11").await?;
    for _ in 0..2 {
        refused_with(
            orders::send(&shop.owner, at(&order)).await,
            "subcontracting.resupply_raised",
        );
    }
    assert_eq!(asked_for(&shop.handle, "A").await?, vec![d("2")], "2 of A are missing");
    Ok(())
}
```

- **Confidence:** high

### 27. Changing an exhibitor's description wipes the website and the booth

- **Where:** `src/modules/company_events/src/exhibit.rs:129` (`describe`)
- **What happens:** All three fields are written on every call, and a field that was not sent becomes empty. The form starts empty, so a person who types only a new description clears the website and takes the booth away from the exhibitor.
- **Code:**
```rust
description = IF $description = '' THEN NONE ELSE $description END,
website = IF $website = '' THEN NONE ELSE $website END,
booth = IF $booth = '' THEN NONE ELSE type::record('event_booth', $booth) END;
```
- **Tried to refute:** The comment says "An empty value clears that part", but absent and empty are treated the same here. Rule 17 of `docs/module-contract.md` (line 1674) says an update writes only the fields the caller named. The form's fields have no default taken from the stored exhibitor.
- **Fix size:** small. Read the three fields through `wire::mentioned`.
- **Proof:** RUN, fails today:
```text
assertion `left == right` failed: only the description was named
  left: (None, None)
 right: (Some("https://northwind.example"), Some("01MB4D0W2QGFDMS4CW068Q2K9S"))
```
```rust
// src/modules/company_events/tests/exhibitors.rs
#[tokio::test]
async fn tmp_3b_a_new_description_keeps_the_website_and_the_booth() -> Result<()> {
    let db = Db::in_memory().await?;
    let (_handle, manager) = workspace(&db).await?;
    let event = agenda::create(&manager, meeting("Open day")).await?;
    let sponsor = exhibit::add_sponsor(
        &manager,
        NewSponsor {
            id: event.row.id.clone(),
            name: "Northwind".into(),
            level: "Gold".into(),
            logo: None,
        },
    )
    .await?;
    let own = spot(&manager, &event.row.id, "A1").await?;
    let sent = |body: serde_json::Value| -> ExhibitorChange {
        serde_json::from_value(body).expect("a change")
    };
    exhibit::describe(
        &manager,
        sent(serde_json::json!({
            "id": event.row.id, "sponsor": sponsor.id, "description": "Tools",
            "website": "https://northwind.example", "booth": own,
        })),
    )
    .await?;
    // What the form sends when only the description is typed.
    let after = exhibit::describe(
        &manager,
        sent(serde_json::json!({
            "id": event.row.id, "sponsor": sponsor.id, "description": "New tools",
        })),
    )
    .await?;
    assert_eq!(
        (after.website.as_deref(), after.booth.as_deref()),
        (Some("https://northwind.example"), Some(own.as_str())),
        "only the description was named"
    );
    Ok(())
}
```

- **Confidence:** high

### 28. Three boxes on the event screen want record ids that the screen never shows

- **Where:** `src/modules/company_events/surfaces/event.toml:340` (`spot_type`), `:427` (`exhibitor_sponsor`), `:455` (`exhibitor_booth`)
- **What happens:** Adding a booth asks for its type, and describing an exhibitor asks for the sponsor and the booth, in free text boxes whose examples are names ("Shell", "Northwind", "A1"). The actions look these up by record id. Typing what the example suggests is refused, and the tables on the screen show names only, so the two forms cannot be used from the screen.
- **Code:**
```toml
field = "boothType"
label = "company_events.field.booth_type"
input = "text"
example = "company_events.example.booth"
```
- **Tried to refute:** The tables' columns are name, price, count, state and level; none shows an id. The browser tests get their ids through the API. The teams screen already solves the same need with `input = "choice"` and `options_at`.
- **Fix size:** small. Use `choice` with `options_at` on `/event/booths`, `/event/sponsors` and `/event/spots`.
- **Proof:** RUN, fails today:
```text
the type's name, as the box suggests: Err(AppError { code: "company_events.no_such_booth", params: {"id": "Shell"}, field: None, status: 404 })
```
```rust
// src/modules/company_events/tests/exhibitors.rs
#[tokio::test]
async fn tmp_3b_the_booth_form_takes_what_its_example_says() -> Result<()> {
    let db = Db::in_memory().await?;
    let (_handle, manager) = workspace(&db).await?;
    let event = agenda::create(&manager, meeting("Open day")).await?;
    exhibit::add_booth(
        &manager,
        NewBooth {
            id: event.row.id.clone(),
            name: "Shell".into(),
            price_kurus: 0,
            count: 1,
        },
    )
    .await?;
    let made = booths::add_spot(
        &manager,
        NewBoothSpot {
            id: event.row.id.clone(),
            booth_type: "Shell".into(),
            name: "A1".into(),
        },
    )
    .await;
    assert!(made.is_ok(), "the type's name, as the box suggests: {made:?}");
    Ok(())
}
```
The other two boxes were only read.
- **Confidence:** high

### 29. Removing a photo from an inspection asks for an id that is not on the screen

- **Where:** `src/modules/inspection/surfaces/one.toml:295` (`photo_id`), `src/modules/inspection/src/photos.rs:67`
- **What happens:** The form has a free text box for the photo and the action compares it with the photo's record id. The photo table shows position, name and checksum. Typing any of these answers "no such photo", so a wrong photo cannot be removed from the screen before the report is issued.
- **Code:**
```rust
.find(|photo| photo.id == input.photo.trim())
.ok_or_else(|| AppError::not_found("inspection.no_such_photo").on_field("photo"))?;
```
- **Tried to refute:** No row action on the photo table removes one, and no column shows the id.
- **Fix size:** small. A choice with `options_at = "/one/photos"`.
- **Proof:** read only, no test was run: the comparison and the table's columns are plain in the files.
- **Confidence:** high

### 30. Somebody whose account is closed cannot be taken off a team

- **Where:** `src/modules/teams/src/teams.rs:179` (`remove_member`), `:66` (`person`)
- **What happens:** `remove_member` looks the person up with the same helper that adding uses, and that helper refuses a disabled or deleted account. When somebody leaves the company and their account is closed first, they stay on the team for good; the screen lists them, offers them for removal, and refuses.
- **Code:**
```rust
Ok(user) if !matches!(user.state.as_str(), "disabled" | "deleted") => Ok(user.id),
_ => Err(AppError::not_found("teams.no_such_person")
```
- **Tried to refute:** An existing test shows that a closed account may not join or lead. It says nothing about removing, and no other action takes a member off.
- **Fix size:** small. Match the person against the team's own members when removing.
- **Proof:** RUN, fails today:
```text
still on the team: Err(AppError { code: "teams.no_such_person", params: {"person": "leaver@example.com"}, field: Some("person"), status: 404 })
```
```rust
// src/modules/teams/tests/rules.rs
#[tokio::test]
async fn tmp_3b_somebody_who_left_can_be_taken_off() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com").await?;
    someone(&handle, "leaver@example.com").await?;
    let team = teams::create(
        &manager,
        NewTeam {
            name: "Night shift".into(),
            lead: None,
            members: vec!["leaver@example.com".into()],
        },
    )
    .await?;
    identity::set_state(&handle, "leaver@example.com", UserState::Disabled).await?;
    let off = teams::remove_member(
        &manager,
        Membership {
            id: team.id.clone(),
            person: "leaver@example.com".into(),
        },
    )
    .await;
    assert!(off.is_ok(), "still on the team: {off:?}");
    Ok(())
}
```

- **Confidence:** high

### 31. An event that has ended goes on selling tickets until somebody marks it done

- **Where:** `src/modules/company_events/src/tickets.rs:46` (`on_sale`)
- **What happens:** Tickets are offered by the event's state and the ticket's own sale window. The event's end is not looked at. With no `sale_until`, which is optional, the public page of a past event still sells tickets.
- **Code:**
```rust
if !crate::agenda::is_open(&row.state) {
    return Ok(Vec::new());
}
let now = handle.now();
```
- **Tried to refute:** No job moves an ended event to `done`. The public list does hide ended events (`src/modules/company_events/src/listing.rs`, `ends_at > $now`), so the page is reached by its own address only.
- **Fix size:** small. Offer nothing, and register nobody, once `ends_at` has passed.
- **Proof:** RUN, fails today:
```text
still on sale: 1
```
```rust
// src/modules/company_events/tests/tickets.rs
#[tokio::test]
async fn tmp_3b_an_event_that_has_ended_sells_nothing() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-25T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    // It was on 2026-10-20, five days ago.
    let event = an_event(&manager, "Open day").await?;
    tickets::create_ticket_type(&manager, &event, a_ticket("Paid", 25_000, 5)).await?;
    let offered = tickets::on_sale(&handle, &event).await?;
    assert!(offered.is_empty(), "still on sale: {}", offered.len());
    Ok(())
}
```

- **Confidence:** high

### 32. A reminder set for before the event is sent after it

- **Where:** `src/modules/company_events/src/mails.rs:116` (`send_due`)
- **What happens:** A mail is sent when its time has passed. For `before_event` nothing checks that the event has not started. Somebody who registers after the reminder's time, or a reminder added late, gets "the event is soon" on the next run, even when the event is over.
- **Code:**
```rust
if due > now {
    continue;
}
```
- **Tried to refute:** Only a cancelled event is skipped. `already` stops a second mail, not a late first one. Sending late but before the start is useful, so only the case after the start is wrong.
- **Fix size:** small. Skip `before_event` once `starts_at` has passed.
- **Proof:** RUN, fails today:
```text
assertion `left == right` failed: the event is over
  left: 1
 right: 0
```
```rust
// src/modules/company_events/tests/mails.rs
#[tokio::test]
async fn tmp_3b_a_mail_before_the_event_is_not_sent_after_it() -> Result<()> {
    templates();
    let db = fresh().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let event = agenda::create(&manager, past("Open day")).await?;
    mails::add(
        &manager,
        NewEventMail {
            id: event.row.id.clone(),
            moment: "before_event".into(),
            offset_n: 1,
            offset_unit: "hours".into(),
            template: "event-soon".into(),
        },
    )
    .await?;
    let free = tickets::create_ticket_type(
        &manager,
        &event.row.id,
        NewTicketType {
            name: "Free".into(),
            price_kurus: 0,
            seat_limit: 5,
            sale_from: None,
            sale_until: None,
        },
    )
    .await?;
    tickets::register(
        &handle,
        Registering {
            ticket: free.id,
            name: "Ada".into(),
            email: "ada@example.com".into(),
        },
    )
    .await?;
    let sent = mails::send_due(&manager).await?;
    assert_eq!(sent.queued, 0, "the event is over");
    Ok(())
}
```

- **Confidence:** high

### 33. Erasing an employee leaves their name in reports where they only took the photos

- **Where:** `src/modules/inspection/src/retention.rs:224` (`erase_for`)
- **What happens:** An employee's erasure looks for reports by the inspection's inspector only. A report also keeps the names of whoever took its photos. If the photos were taken by one person and the visit finished by another, erasing the first changes nothing: the name stays in the row and in the PDF.
- **Code:**
```rust
OR ($kind = 'employees'
    AND inspection.inspector = type::record('employees', $record))
```
- **Tried to refute:** The README declares "customer, inspector and photo-taker names" personal, and `expire` clears `photo_taker_names`, so the field is meant to be covered. A visit can be given to another inspector while it is under way, and a manager may add photos.
- **Fix size:** small to medium. Also match reports whose photos were uploaded by that employee's account.
- **Proof:** RUN, fails today:
```text
assertion `left == right` failed: Aylin's data was erased
  left: Some("Aylin Kaya")
 right: None
```
```rust
// src/modules/inspection/tests/rules.rs
#[tokio::test]
async fn tmp_3b_a_photo_taker_s_erasure_reaches_the_report() -> Result<()> {
    let world = ready().await?;
    authorise(&world, &world.card_b, &world.lifting, &world.marmara).await?;
    let open = under_way(&world).await?;
    let shot = picture(&world.a, "image/jpeg", Retention::Regulated).await?;
    let with = photos::add(
        &world.a,
        Photo {
            id: open.row.id.clone(),
            position: 1,
            file: shot.id,
        },
    )
    .await?;
    // Aylin took the photo; Berk finishes the visit.
    let given = visits::assign(
        &world.owner,
        Assigning {
            id: with.row.id.clone(),
            version: with.row.version,
            inspector: world.card_b.clone(),
        },
    )
    .await?;
    let ticked = visits::tick(
        &world.b,
        Ticking {
            id: given.row.id.clone(),
            position: 1,
            verdict: "in_order".into(),
            note: None,
        },
    )
    .await?;
    let done = visits::complete(
        &world.b,
        At {
            id: ticked.row.id.clone(),
            version: ticked.row.version,
        },
    )
    .await?;
    let said = visits::conclude(
        &world.b,
        Conclusion {
            id: done.row.id.clone(),
            version: done.row.version,
            conclusion: "Fit for use.".into(),
        },
    )
    .await?;
    let issued = reports::issue(&world.owner, issuing(&said.row.id, said.row.version)).await?;
    let report = &issued.reports[0];
    assert_eq!(report.photo_taker_names.as_deref(), Some("Aylin Kaya"));
    retention::erase_for(&world.owner, "employees", &world.card_a).await?;
    let after = reports::by_id(&world.owner, &report.id).await?;
    assert_eq!(after.photo_taker_names, None, "Aylin's data was erased");
    Ok(())
}
```

- **Confidence:** high

### 34. After 500 reports with an ended hold, the next one never gets its readers back

- **Where:** `src/modules/inspection/src/retention.rs:276` (`sweep`), `BATCH` at `:19`
- **What happens:** The nightly run gives a report back to its ordinary readers when its legal hold ends. It takes the first 500 by id, and a report that was given back still matches the next night. The same 500 are done every night and the 501st is never reached; its PDF stays closed to ordinary readers.
- **Code:**
```rust
  AND legal_hold_until != NONE
  AND legal_hold_until <= type::datetime($now)
  AND retention_until > type::datetime($now)
ORDER BY id LIMIT {BATCH};
```
- **Tried to refute:** Nothing in the released loop writes to the report row. The first query does not have the problem, since an expired report stops matching. A new review of the report would open it, by hand. It needs 500 past holds, so few workspaces will meet it.
- **Fix size:** small. Mark the released row, or read on by cursor.
- **Proof:** RUN, fails today:
```text
assertion `left == right` failed: the hold has ended and three nights have passed
  left: Some("inspection.retention")
 right: Some("inspection.read")
```
```rust
// src/modules/inspection/tests/rules.rs
#[tokio::test]
async fn tmp_3b_the_sweep_reaches_the_report_after_the_first_batch() -> Result<()> {
    tmp_3b_swept_after(500).await
}

async fn tmp_3b_swept_after(others: i64) -> Result<()> {
    let world = ready().await?;
    let ready = ready_to_issue(&world).await?;
    let issued = reports::issue(&world.owner, issuing(&ready.row.id, ready.row.version)).await?;
    let report = issued.reports[0].clone();
    // 500 older reports whose hold ended long ago and which are still kept.
    world
        .handle
        .conn()
        .query(
            "FOR $n IN array::range(1, $others + 1) {
                 CREATE type::record('inspection_report', string::concat('0-', <string> $n)) SET
                     inspection = type::record('inspection', $inspection),
                     number = string::concat('OLD-', <string> $n), revision = $n + 10,
                     reason = 'old', file = string::concat('gone-', <string> $n),
                     digest = 'digest', retention_state = 'active', purpose = 'Safety',
                     retention_until = d'2027-10-30T09:00:00Z',
                     legal_basis = 'Court order', legal_hold_until = d'2026-01-01T00:00:00Z',
                     issued_by = type::record('app_user', $by);
             };",
        )
        .bind(("inspection", ready.row.id.clone()))
        .bind(("by", world.user_a.clone()))
        .bind(("others", others))
        .await?
        .check()?;
    retention::review(
        &world.owner,
        Reviewing {
            id: report.id.clone(),
            version: report.retention_version,
            purpose: "Safety".into(),
            retention_until: "2027-10-30T09:00:00Z".into(),
            legal_basis: Some("Court order 2026/123".into()),
            legal_hold_until: Some("2026-11-10T09:00:00Z".into()),
        },
    )
    .await?;
    let after = later(&world, 31).await?;
    for _ in 0..3 {
        retention::sweep(&after).await?;
    }
    let file = files::get(&world.handle, &report.file).await?;
    assert_eq!(
        file.read_permission.as_deref(),
        Some("inspection.read"),
        "the hold has ended and three nights have passed"
    );
    Ok(())
}

#[tokio::test]
async fn tmp_3b_the_sweep_reaches_the_report_after_ten() -> Result<()> {
    tmp_3b_swept_after(10).await
}
```
The same test with ten other reports passes.
- **Confidence:** high

### 35. Emptying a vehicle's seats or doors is answered as saved and keeps the old number

- **Where:** `src/modules/vehicles/src/model.rs:301` to `:304`, `src/modules/vehicles/src/fleet.rs:399`
- **What happens:** The change reads both through `optional_whole`, which turns an empty box and `null` into the same thing as "not sent". The person empties the box, the save succeeds, and the number is still there.
- **Code:**
```rust
#[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
pub seats: Option<i64>,
#[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
pub doors: Option<i64>,
```
- **Tried to refute:** The helper's own comment says a field that must tell "left out" from "emptied" is `mentioned_whole`'s. The update statement is already written to clear (`$seats ?? NONE`). Other fields of the same change do clear.
- **Fix size:** small. Use `mentioned_whole`.
- **Proof:** RUN, fails today:
```text
assertion `left == right` failed: the box was emptied and saved
  left: Some(5)
 right: None
```
```rust
// src/modules/vehicles/tests/rules.rs
#[tokio::test]
async fn tmp_3b_emptied_seats_are_cleared() -> Result<()> {
    let (_db, _handle, manager) = on("2026-11-17").await?;
    let van = a_van(&manager, "34 CD 456").await?;
    let sent = |version: i64, seats: serde_json::Value| -> VehicleChange {
        serde_json::from_value(serde_json::json!({
            "id": van.listed.row.id, "version": version, "seats": seats,
        }))
        .expect("a change")
    };
    let five = fleet::update(&manager, sent(van.listed.row.version, 5.into())).await?;
    assert_eq!(five.listed.row.seats, Some(5));
    let emptied = fleet::update(
        &manager,
        sent(five.listed.row.version, serde_json::Value::Null),
    )
    .await?;
    assert_eq!(emptied.listed.row.seats, None, "the box was emptied and saved");
    Ok(())
}
```

- **Confidence:** high

### 36. A vehicle contract cannot be ended or corrected, nor an emergency contact, from any screen

- **Where:** `src/modules/vehicles/src/actions.rs:387` and `:401`, `src/modules/emergency/src/actions.rs:161`
- **What happens:** `vehicles.end_contract`, `vehicles.update_contract` and `emergency.update_contact` exist, but no screen has a form or button for them. A contract that was renewed stays "overdue" beside the new one, and an emergency contact with a wrong number stays in the book. The same holds for `vehicles.archive_model` and `vehicles.archive_service_type`.
- **Code:**
```rust
name: "emergency.update_contact",
```
- **Tried to refute:** Searched both modules' `surfaces/` and `src/apps/web/src`: `vehicle.toml` has only `add_contract`, `contacts.toml` only `add_contact`. The actions work through the API.
- **Fix size:** medium. One form for each; no change to the actions.
- **Proof:** read only, no test was run: it is an absence in the screens.
- **Confidence:** high on the fact, medium on whether it is planned work

### 37. A product whose own 13-digit barcode starts with 21 or 23 cannot be found by scanning it

- **Where:** `src/modules/products/src/gs1.rs:231` (`embedded`), `src/modules/products/src/actions/records.rs:150` (`scan`)
- **What happens:** Such a code is always read as a weight or price label, and only its first seven digits are looked up. A product saved with the full 13 digits is accepted without a word, and scanning it then answers that nothing was scanned.
- **Code:**
```rust
let amount: i64 = text[7..12].parse().ok()?;
let mut out = plain(&text[..7]);
```
- **Tried to refute:** The README describes the weight and price rule, so the reading is deliberate; that a full code may be stored and then never found is not mentioned. Codes from 20 to 29 are for a shop's own use, so the code is a valid one.
- **Fix size:** small. Look the whole code up first, or refuse to store it.
- **Proof:** RUN, fails today:
```text
assertion `left == right` failed
  left: Err("products.nothing_scanned")
 right: Ok("01MB4EKJSJ9Q5WFY6BZ8Q8YY2C")
```
```rust
// src/modules/products/tests/barcode.rs
#[tokio::test]
async fn tmp_3b_a_stored_barcode_is_found_by_scanning_it() -> Result<()> {
    let handle = ready().await?;
    let made = actions::create(
        &handle,
        NewRecord {
            sku: "OWN-LABEL".into(),
            name: "Own label".into(),
            barcode: Some("2112345001500".into()),
            customs_code: None,
            unit: "PCS".into(),
            kind: None,
        },
    )
    .await?;
    let scanned = actions::scan(&handle, "2112345001500").await;
    assert_eq!(scanned.map(|row| row.id).map_err(|err| err.code), Ok(made.id));
    Ok(())
}
```

- **Confidence:** medium: the behaviour is certain, whether it counts as a defect is a judgement

### 38. An event for a department does not say which one

- **Where:** `src/modules/company_events/src/agenda.rs:96` (`event`)
- **What happens:** The "for whom" row is filled for a team only. For a department it is empty.
- **Code:**
```rust
let for_whom = match (row.audience.as_str(), &row.team) {
    ("team", Some(team)) if ctx.workspace_has("teams") => {
        xlarge_module_teams::published::name_of(handle, team).await?
    }
    _ => None,
};
```
- **Tried to refute:** The field's comment in `src/modules/company_events/src/model.rs:54` reads "The team's or the department's name, where it is for one." The screen has no other row that names the department.
- **Fix size:** small.
- **Proof:** read only, no test was run: the match has no arm for it.
- **Confidence:** high, minor

## What was read

### website

Read in full or nearly so: `src/`, `schema.surql`, `extends.surql`, `module.toml`, `surfaces/`, the English help, the README and the English dictionary. Callers read: the site's shop, product, page, event, account, blog, forum, job, editor and directory handlers, the coupon, standing and payment ports, and the parts of `payment` and `company_events` that the cart and tickets use. Tests read closely: cart, cart_reminder, stock_notice, event_tickets, parity. Read in part: the other tests (coupon, collect, feed, rules, variants), `docs/module-contract.md`, a few long source files (`showcase.rs`, `editor.rs`, `mail.rs`, `compare.rs`, `forum/write.rs`, whose ends or beginnings were skimmed). Not read: the Turkish and German help and dictionaries, the remaining browser tests, and the recent commits' full diffs (one was opened).

### company_events, emergency, inspection, products, subcontracting, teams, vehicles

Source, schema, module file, screens and English help of the seven modules, and the callers of what they publish. NOT read in full: the middle of the company_events schema; part of the product update statement; the end of the failure path when a subcontract order is sent; `lib.rs` and some event, approval and hook files; parts of the inspection and vehicles action lists; the Turkish and German help and translations; the existing tests (only those that touch a finding); `docs/module-contract.md` beyond its first part and the rules quoted. Of the recent commits the log was read and one diff looked at, so a second look-alike of a recent fix may have been missed.

## Dropped

### website

- The product page shows no price for a product without sizes: the README says it does, but a test asserts that it does not. The README or the page needs a decision.
- `/jobs` and the sitemap stop at 200 postings: true, and not realistic for a company's own openings.
- A forum refuses question 201 with "That is too long." The limit is deliberate; only the message is poor.
- The cart reminder's `LIMIT 500` before the waiting time is checked: reminded carts leave the set, so the queue moves on.
- A reminder for a cart with no lines: an existing test expects it.
- A customer told once that a product is back is not told again: written as deliberate.
- Two people replacing the same redirect, extra line, pickup choice, delivery bands or post tags at once (delete, then create): possible, with a very small window and no lasting harm shown.
- Two adds of the same product at the same moment can lose one: real, but only one visitor shares a cart with themselves.
- The editor's Add button goes past 100 blocks, and the next press is refused: needs a page of 100 blocks.
- A member's "joined" day and a post's date are shown in UTC: visible only around midnight, and the post's date is written out as a full UTC time.
- The visitor list, `website.list` and the redirect list: each pages correctly.

### company_events, emergency, inspection, products, subcontracting, teams, vehicles

- Two booths added at once passing the type's count (company_events): the check is in code before the write, but a temporary test with two at once passed, so it is not shown.
- The driver set on a vehicle stays named as the next driver (vehicles): a temporary test shows it does (left `Some("Ada Lovelace")`, right `None`), but the row can be emptied by hand and nothing says it should clear itself.
- An alert for the contracts of a retired vehicle (vehicles): the query has no state filter; may be wanted, since the contract still runs.
- Tags written after the product's version moves, in a second transaction (products): real, but only a failure between the two shows it; read only.
- A contract's start day accepted and then refused as read-only (vehicles): an existing test expects the refusal.
- Archived subcontractors offered for a new order (subcontracting): the action refuses them with a clear message.
- Held inspections missing from the ordinary list (inspection): an existing test says it is deliberate.
- An emergency plan's leader and title not editable on its screen, and drills beyond the newest 200 out of reach there: minor, read only.
- Help says an amendment "gives the previous report number" while the code and README give the first number (inspection): wording only.
