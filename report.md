# Modules 6: reading report

Modules: appointment, dealers, employees, esign, feedback, sales, trainings, weighbridge.

Read at `main` of yerly-tech/xlarge, commit `ded65fa73cc3f01a22df151e1992e71e11c2dc13` (2026-12-30). No product code was changed.

33 findings: 28 have a temporary test that states the right behaviour, was run and fails today; 5 were only read. Each entry says which, and names any part of it that was only read. A few turn on what was intended, and they say so. The temporary tests are quoted here and are not in the repository.

## In short

1. Changing an appointment type's hours offers a taken hour again (test run, high)
2. An order made from an accepted quote loses the loyalty discount (test run, high)
3. Revising a quote drops its loyalty discount and its extra PDF pages (test run, high)
4. A grid or a combo that is refused leaves part of its lines on the document (test run, high)
5. A price rule cannot be changed or archived on its screen (read only, high)
6. An archived dealer cannot be found to be restored (test run, high)
7. After a signing lock runs out, one mistake locks again (test run, high)
8. The right to sign is given to a person only by their internal account id (test run, high)
9. The form that signs has no field for the app's code (read only, medium)
10. Reseller load and offers stop at the first 500 leads (test run, high)
11. The portal's free times stop at 300 without a word (test run, high)
12. A type that closes late is offered a time that ends after closing (test run, high)
13. An archived customer stays on the public partners page (test run, high)
14. The accrued-revenue preview ignores the loyalty discount (read only, medium)
15. The quote's help describes things no screen offers (read only, high)
16. The weighbridge list mixes grams and kilograms under one heading (read only, medium)
17. A certificate renewed in time still rings as expired (test run, high)
18. A running contract cannot be ended on any screen, so a raise cannot be entered (test run, high)
19. Somebody who left cannot be found again, so Hire again cannot be reached (test run, high)
20. An outside learner never sees what a lesson says (test run, high)
21. Passing the next revision does not renew an expired competence (test run, high)
22. A course put away stays somebody's late course, with no way to pass it (test run, high)
23. The bell rings about people who have left (test run, medium)
24. What a position needs, and an hour's cost, have no screen (test run, high)
25. Changing a skill's level erases its years, note and day (test run, high)
26. A correction leaves the wrong line on the resume (test run, high)
27. A pass cut off before its certificate never gets one (test run, high)
28. An outside certificate is dated by UTC, not by the workspace's day (test run, high)
29. A field cannot be emptied, and the save says it worked (test run, high)
30. A Turkish question kind in capitals becomes a scale (test run, high)
31. A reviewer whose account is closed cannot be taken off (test run, high)
32. An archived course or workplace cannot be brought back (test run, high)
33. Two small limits in what is typed (test run, high)

## Findings: sales, dealers, esign, appointment, weighbridge

### 1. Changing an appointment type's hours offers a taken hour again

- **Where:** `src/modules/appointment/src/booking/slots.rs:88`, `src/modules/appointment/src/booking/types.rs:265`

- **What happens:** A type of 60 minutes, one at a time, opens at 09:00 and has a booking 09:00-10:00. The opening is changed to 09:30. The grid moves by half an hour, places taken are looked up by the exact start only, so 09:30-10:30 is free and a second customer is booked into the occupied half hour. The type's length is fixed for this very reason; its opening is not.

- **Code:**

```rust
.into_iter()
.map(|(time, local, at)| {
    let used = taken
        .iter()
        .find(|(key, _)| *key == slot_key(at))
        .map_or(0, |(_, used)| *used);
```

- **Tried to refute:** The booking statement counts the same exact-start key, so it does not stop the second booking either. The check on whoever takes the appointment helps only when a taker is named; a portal booking names none. No warning or refusal exists in the type's update.

- **Fix size:** medium: count places by overlap with booked appointments of the type, or refuse a new opening that is off the grid of booked ones.

- **Proof:** RUN, fails with `09:00-10:00 is taken, one at a time, yet 09:30-10:30 was booked` (tests/rules.rs:730). `kind_of` builds a type with capacity 1 on all days; `r6a_world` is a workspace at 2026-10-14 06:00 UTC with an owner and a customer.

```rust
fn kind_of(name: &str, minutes: i64, opens: &str, closes: &str) -> NewType {
    NewType {
        name: name.into(),
        minutes,
        capacity: Some(1),
        bookable: Some(true),
        weekdays: Some("1-7".into()),
        opens: opens.into(),
        closes: closes.into(),
    }
}

async fn r6a_world() -> Result<(Db, Handle, Ctx, String)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T06:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let olga = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    let customer = a_customer(&handle, "Acme Foods").await?;
    Ok((db, handle, olga, customer))
}

#[tokio::test]
async fn r6a_a_taken_hour_is_not_offered_again_after_the_hours_change() -> Result<()> {
    let (_db, handle, olga, customer) = r6a_world().await?;
    let kind = booking::create_type(&olga, kind_of("Visit", 60, "09:00", "12:00"))
        .await?
        .row;
    booking::create(&olga, at(&kind.id, &customer, "2026-10-15T09:00", None)).await?;
    booking::update_type(
        &olga,
        TypeChange {
            id: kind.id.clone(),
            version: kind.version,
            name: None,
            capacity: None,
            bookable: None,
            weekdays: None,
            opens: Some("09:30".into()),
            closes: None,
            archived: None,
        },
    )
    .await?;
    let other = a_customer(&handle, "Beta Labs").await?;
    let second = booking::create(&olga, at(&kind.id, &other, "2026-10-15T09:30", None)).await;
    assert!(
        second.is_err(),
        "09:00-10:00 is taken, one at a time, yet 09:30-10:30 was booked"
    );
    Ok(())
}
```

- **Confidence:** high

### 2. An order made from an accepted quote loses the loyalty discount

- **Where:** `src/modules/sales/src/orders/write.rs:111`

- **What happens:** A quote of 120.00 with 12.00 off for a loyalty code is accepted at 108.00. **Make the order** writes an order of 120.00, and its invoice follows the order. The code or gift card is already spent.

- **Code:**

```rust
code = $code, quote = $quote, partner = $quote.partner,
currency = $quote.currency, note = $quote.note,
prepayment_percent = $quote.prepayment_percent,
prepayment_state = IF $quote.prepayment_percent = NONE THEN NONE ELSE 'due' END,
salesperson = type::record('app_user', $by),
created_by = type::record('app_user', $by);
```

- **Tried to refute:** The other way to an order, accepting a quote with an advance, does copy it (`src/modules/sales/src/actions/decisions.rs:245`: `loyalty_discount = $quote.loyalty_discount ?? 0`), so leaving it out is not a choice. Nothing later moves the discount. Reach: the only screen with an Apply button for a code is the till, so today a quote gets a discount through the `loyalty.apply` action rather than a form.

- **Fix size:** small: copy the field in the same CREATE.

- **Proof:** RUN, fails with `left: 120.00 right: 108.00` (tests/reading_6a.rs:83).

```rust
async fn discounted(world: &rules::World) -> Result<Quote> {
    let quote = actions::create(&world.ctx, a_quote(&world.customer)).await?;
    actions::add_line(
        &world.ctx,
        NewLine {
            id: quote.row.id.clone(),
            version: None,
            panel: None,
            product: None,
            variant: None,
            description: Some("Visit".into()),
            qty: Decimal::ONE,
            unit: None,
            unit_price: Some(d("100")),
            discount: None,
            vat_code: Some("KDV20".into()),
        },
    )
    .await?;
    let statement = xlarge_module_sales::published::loyalty_discount_statement("quote")
        .expect("a quote takes a loyalty discount");
    world
        .handle
        .conn()
        .query(statement)
        .bind(("document", quote.row.id.clone()))
        .bind(("amount", 1200))
        .await?
        .check()?;
    let quote = actions::get(&world.handle, &quote.row.id).await?;
    assert_eq!(quote.gross, d("108.00"));
    actions::send(&world.ctx, at(&quote)).await
}

#[tokio::test]
async fn r6a_an_order_from_a_quote_keeps_its_loyalty_discount() -> Result<()> {
    let world = rules::ready().await?;
    let sent = discounted(&world).await?;
    let accepted = actions::accept(&world.ctx, at(&sent)).await?;
    let order = orders::from_quote(
        &world.ctx,
        serde_json::from_value(serde_json::json!({ "id": accepted.row.id })).expect("an id"),
    )
    .await?;
    assert_eq!(order.gross, accepted.gross);
    Ok(())
}
```

- **Confidence:** high

### 3. Revising a quote drops its loyalty discount and its extra PDF pages

- **Where:** `src/modules/sales/src/actions/decisions.rs:390`

- **What happens:** **Revise** copies the lines, the advance, the team and the chosen optional lines, but not the loyalty discount and not the uploaded pages. The revision of a 108.00 quote is 120.00, and its PDF is printed without the appended pages. Nothing says so.

- **Code:**

```rust
CREATE type::record('quote', $id) SET
    company = $old.company ?? type::record('company', 'the'),
    code = $old.code, revision = $revision, partner = $old.partner,
    currency = $old.currency, valid_until = $old.valid_until, note = $old.note,
    prepayment_percent = $old.prepayment_percent,
    created_by = type::record('app_user', $by);
```

- **Tried to refute:** The README says a revision copies lines and is silent on the rest, but every other part of the quote is carried. A spent single-use code cannot be applied again. Reach: both are set through actions; no quote form sets them today.

- **Fix size:** small: copy the field, and the page rows with the new quote.

- **Proof:** RUN, both fail: `left: 120.00 right: 108.00` (tests/reading_6a.rs:92) and `left: Array [] right: Array [String(...)]` (tests/extras.rs:360). `discounted` is in the finding above.

```rust
#[tokio::test]
async fn r6a_a_revision_keeps_its_loyalty_discount() -> Result<()> {
    let world = rules::ready().await?;
    let sent = discounted(&world).await?;
    let revised = actions::revise(&world.ctx, at(&sent)).await?;
    assert_eq!(revised.gross, sent.gross);
    Ok(())
}
```

```rust
#[tokio::test]
async fn r6a_a_revision_keeps_the_extra_pages() -> Result<()> {
    let world = ready().await?;
    let quote = actions::create(
        &world.ctx,
        NewQuote {
            partner: world.customer.clone(),
            currency: None,
            valid_until: None,
            note: None,
            prepayment_percent: None,
        },
    )
    .await?;
    actions::add_line(
        &world.ctx,
        NewLine {
            id: quote.row.id.clone(),
            version: None,
            panel: None,
            product: None,
            variant: None,
            description: Some("Sampling visit".into()),
            qty: Decimal::ONE,
            unit: None,
            unit_price: Some(Decimal::from(100)),
            discount: None,
            vat_code: Some("KDV20".into()),
        },
    )
    .await?;
    let quote = actions::get(&world.handle, &quote.row.id).await?;
    let file = attach(&world, &quote.row.id, "a.pdf", one_page("A", Paper::A4)).await?;
    let quote = extras::add(
        &world.ctx,
        NewExtraPage {
            id: quote.row.id.clone(),
            version: quote.row.version,
            file,
            position: None,
        },
    )
    .await?;
    let sent = actions::send(&world.ctx, at(&quote)).await?;
    let before = actions::sheet(&world.ctx, &sent.row.id, None).await?;
    let revised = actions::revise(&world.ctx, at(&sent)).await?;
    let after = actions::sheet(&world.ctx, &revised.row.id, None).await?;
    assert_eq!(
        after["printed"]["extraPages"],
        before["printed"]["extraPages"]
    );
    Ok(())
}
```

- **Confidence:** high

### 4. A grid or a combo that is refused leaves part of its lines on the document

- **Where:** `src/modules/sales/src/matrix.rs:68`, `src/modules/sales/src/combos.rs:116` and `:133`

- **What happens:** Quantities typed on an order's grid become lines one at a time, each in its own transaction. When a later cell is refused (its variant is archived), the earlier cells are already on the order while the form shows an error. Correcting the cell and pressing again adds the earlier ones twice. A combo does the same: when its second part has no VAT rate, the first part stays, at its share of the combo's price.

- **Code:**

```rust
for cell in wanted {
    let variant = products::variant_on_use(handle, &product.id, cell.values).await?;
    orders::add_line(
        ctx,
        NewLine {
```

- **Tried to refute:** Quantities and the shape of the grid are checked first, but variants, VAT and prices are not. The grid is on the order's screen; the combo actions have no form today. The purchase module's grid has the same loop (seen, not tested).

- **Fix size:** medium: resolve every line first and write them in one transaction.

- **Proof:** RUN, both fail with `lines left after the refusal`, `left: 1 right: 0` (tests/reading_6a.rs:237 and :164); the refusals were `products.variant_archived` and `sales.vat_required`. `product` creates a product, `priced` sets its list price and VAT.

```rust
#[tokio::test]
async fn r6a_a_refused_grid_leaves_no_line_behind() -> Result<()> {
    let world = rules::ready().await?;
    let made = product(&world, "TSHIRT").await?;
    priced(&world, &made.id, "100", Some("KDV20")).await?;
    let attribute = |name: &str, one: &str, two: &str| NewAttribute {
        name: name.into(),
        values: vec![one.into(), two.into()],
        sequence: None,
    };
    let size = product_variants::add_attribute(&world.handle, attribute("Size", "M", "L")).await?;
    let colour =
        product_variants::add_attribute(&world.handle, attribute("Colour", "Red", "Blue")).await?;
    product_variants::set_on_product(
        &world.handle,
        ProductAttributes {
            id: made.id.clone(),
            version: products::get(&world.handle, &made.id).await?.version,
            attributes: vec![size.id.clone(), colour.id.clone()],
        },
    )
    .await?;
    let grid = matrix::order_matrix(
        &world.ctx,
        MatrixAsk {
            product: "TSHIRT".into(),
        },
    )
    .await?;
    let (medium, large) = (&grid.rows.values[0].id, &grid.rows.values[1].id);
    let red = &grid.columns.values[0].id;
    let gone = product_variants::add_variant(
        &world.handle,
        NewVariant {
            product: made.id.clone(),
            code: Some("TS-LR".into()),
            barcode: None,
            values: vec![large.clone(), red.clone()],
            price_extra: None,
            cost: None,
        },
    )
    .await?;
    product_variants::archive_variant(&world.handle, &gone.id, gone.version).await?;
    let order = orders::create(
        &world.ctx,
        NewOrder {
            partner: world.customer.clone(),
            currency: None,
            note: None,
        },
    )
    .await?;
    let cell = |size: &str| MatrixCell {
        values: vec![size.to_string(), red.clone()],
        qty: d("2"),
    };
    let refused = matrix::apply_matrix(
        &world.ctx,
        ApplyMatrix {
            id: order.row.id.clone(),
            product: "TSHIRT".into(),
            cells: vec![cell(medium), cell(large)],
        },
    )
    .await
    .expect_err("an archived variant");
    println!("grid refused with {}", refused.code);
    let order = orders::get(&world.handle, &order.row.id).await?;
    assert_eq!(order.lines.len(), 0, "lines left after the refusal");
    Ok(())
}

#[tokio::test]
async fn r6a_a_refused_combo_leaves_no_line_behind() -> Result<()> {
    let world = rules::ready().await?;
    let meal = product(&world, "MEAL").await?;
    let cola = product(&world, "COLA").await?;
    let fries = product(&world, "FRIES").await?;
    priced(&world, &meal.id, "10.00", None).await?;
    priced(&world, &cola.id, "4.00", Some("KDV20")).await?;
    let group = |name: &str, product: &str| GroupDraft {
        name: name.into(),
        pick: Some(1),
        products: vec![product.into()],
    };
    let saved = xlarge_module_products::combos::set(
        &world.handle,
        ComboDraft {
            product: meal.id.clone(),
            version: meal.version,
            groups: vec![group("Drink", &cola.id), group("Side", &fries.id)],
        },
    )
    .await?;
    let pick = |index: usize, product: &str| xlarge_module_products::published::ComboPick {
        group: saved.groups[index].id.clone(),
        products: vec![product.into()],
    };
    let quote = actions::create(&world.ctx, a_quote(&world.customer)).await?;
    let refused = combos::add_quote(
        &world.ctx,
        AddCombo {
            id: quote.row.id.clone(),
            combo: meal.id.clone(),
            choices: vec![pick(0, &cola.id), pick(1, &fries.id)],
        },
    )
    .await
    .expect_err("a part with no VAT");
    println!("combo refused with {}", refused.code);
    let quote = actions::get(&world.handle, &quote.row.id).await?;
    assert_eq!(quote.lines.len(), 0, "lines left after the refusal");
    Ok(())
}
```

- **Confidence:** high

### 5. A price rule cannot be changed or archived on its screen

- **Where:** `src/modules/sales/surfaces/price_rules.toml:30`

- **What happens:** The screen has a form that adds a rule and a table whose rows open nothing. A mistyped rule goes on pricing quotes, orders and the till. The action takes an id and a version to change or archive a rule, but no form sends them.

- **Code:**

```toml
parent = "root"
dialog = true
icon = "plus"
title = "sales.action.add_price_rule"
submit = "sales.set_price_rule"
submit_label = "sales.action.add_price_rule"
```

- **Tried to refute:** Searched every screen and the web client for the action: this form is its only use. The form's **archived** box only adds a rule that is archived from the start. The way round is another rule with a lower order that matches the same sales.

- **Fix size:** small: a row that opens the rule, or row fields that send id and version.

- **Proof:** read only, no test was run: the gap is the absence of a control.

- **Confidence:** high

### 6. An archived dealer cannot be found to be restored

- **Where:** `src/modules/dealers/surfaces/dealers.toml:71`

- **What happens:** The help says archiving pauses access until the dealer is restored. The list hides archived dealers and has no box to show them, so nobody can reach the dealer's screen, where **Restore** is. Marking the partner again answers that it is already a dealer.

- **Code:**

```toml
parent = "root"
rows = "/dealers"
search = true
row_action = "screen:dealers.dealer"

[[components.columns]]
```

- **Tried to refute:** The list's action takes `includeArchived`, and the partners list has the box for it. The dealer's card on the partner's screen has no button to the dealer's own screen. Only a saved address still opens it.

- **Fix size:** small: the same filter field as on the partners list.

- **Proof:** RUN, fails with `no field on the dealers screen asks for archived dealers` (tests/assign.rs:538).

```rust
#[test]
fn r6a_the_dealers_screen_can_show_archived_dealers() {
    let (_, text) = xlarge_module_dealers::SURFACES
        .iter()
        .find(|(name, _)| *name == "dealers.dealers")
        .expect("the screen");
    assert!(
        text.contains("field = \"includeArchived\""),
        "no field on the dealers screen asks for archived dealers"
    );
}
```

- **Confidence:** high

### 7. After a signing lock runs out, one mistake locks again

- **Where:** `src/modules/esign/src/signing.rs:227`

- **What happens:** Three wrong passwords lock signing for fifteen minutes. The count is cleared only by a right password, so when the lock has run out the first mistake is counted as the fourth and locks for another fifteen minutes.

- **Code:**

```rust
"LET $n = (UPSERT type::record('signing_lock', $user)
     SET failures = (failures ?? 0) + 1
     RETURN VALUE failures);
 IF $n[0] >= 3 {
     UPDATE type::record('signing_lock', $user) SET locked_until = <datetime>$until;
 };
```

- **Tried to refute:** The sign-in lock had this rule written down and handled: `src/platform/src/identity/opening.rs` clears a lock that has run out first, "so the first mistake after a lockout is the first mistake rather than the sixth". Nothing in the signing module does.

- **Fix size:** small: start the count at one when `locked_until` has passed.

- **Proof:** RUN, fails with `left: "esign.locked" right: "esign.wrong_again"` (tests/rules.rs:638).

```rust
#[tokio::test]
async fn r6a_the_first_mistake_after_a_lock_is_the_first() -> Result<()> {
    let desk = ready().await?;
    let signer = signed_in(&desk.db, "analyst@example.com").await?;
    signing::generate(&signer).await?;
    for _ in 0..3 {
        signing::sign(&signer, as_reviewed(&desk.report, Some("wrong one"), None))
            .await
            .expect_err("wrong");
    }
    desk.handle
        .conn()
        .query(
            "UPDATE type::record('signing_lock', $user)
             SET locked_until = time::now() - 1m",
        )
        .bind(("user", signer.actor().to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let once = signing::sign(&signer, as_reviewed(&desk.report, Some("wrong one"), None))
        .await
        .expect_err("wrong");
    assert_eq!(once.code, "esign.wrong_again");
    Ok(())
}
```

- **Confidence:** high

### 8. The right to sign is given to a person only by their internal account id

- **Where:** `src/modules/esign/surfaces/rights.toml:64`, `src/modules/esign/src/matrix.rs:92`

- **What happens:** The help tells the manager to select a person. The **Person** field is a plain text box and what is typed is looked up as an account id; a name or an e-mail address is answered with `identity.user_not_found`. The table then shows the id as well.

- **Code:**

```toml
id = "user"
type = "Field"
parent = "grant"
field = "user"
label = "esign.field.person"
input = "text"
```

- **Tried to refute:** No other lookup follows, and the field carries no example or hint. Giving the right to a role works.

- **Fix size:** small: a record field that picks an account, and its name in the table.

- **Proof:** RUN, fails with `left: Some("identity.user_not_found") right: None` (tests/rules.rs:657). A picker would settle it without accepting an address.

```rust
#[tokio::test]
async fn r6a_a_person_is_granted_by_the_address_people_know() -> Result<()> {
    let desk = ready().await?;
    let manager = signed_in(&desk.db, "analyst@example.com").await?;
    person_as(&desk.db, &desk.handle, "chemist@example.com", Role::Staff).await?;
    let granted = matrix::grant(
        &manager,
        Grant {
            document_kind: "report".into(),
            meaning: "authored".into(),
            role: None,
            user: Some("chemist@example.com".into()),
        },
    )
    .await;
    assert_eq!(granted.err().map(|err| err.code), None);
    Ok(())
}
```

- **Confidence:** high

### 9. The form that signs has no field for the app's code

- **Where:** `src/modules/esign/surfaces/list.toml:88`

- **What happens:** Signing accepts the password or the code from the app, and the refusal says so. The form has only a password, and requires it. Somebody whose account has no password (an invited or single sign-on account) cannot sign here.

- **Code:**

```toml
parent = "sign"
field = "password"
label = "esign.field.password"
input = "password"
when = "/signing/{documentKind}/{meaning}"
checks = ["required"]
```

- **Tried to refute:** The action does take `appCode`, and another signing form offers it (`src/modules/qms/surfaces/annual_reports.toml:47`). A person with a password is not affected.

- **Fix size:** small: add the field, neither one required alone.

- **Proof:** read only, no test was run: the gap is the absence of a field.

- **Confidence:** medium

### 10. Reseller load and offers stop at the first 500 leads

- **Where:** `src/modules/dealers/src/assign.rs:570` and `:263`

- **What happens:** Resellers of the same place and tier should share leads by how many open ones each has. The count reads the 500 oldest offered or accepted rows, closed leads among them, and only then drops the closed ones. Past 500, new open leads are not counted, every load is 0, and the reseller with the smallest id gets every lead. A reseller's own offers page likewise shows only its 500 oldest, so new offers are missing.

- **Code:**

```rust
    "SELECT record::id(id) AS id, record::id(dealer) AS dealer
     FROM dealer_lead WHERE state IN ['offered', 'accepted']
     ORDER BY id LIMIT {MOST}"
))
```

- **Tried to refute:** A closed lead keeps its state here, so old rows never leave the set. Fewer than 500 in total behaves correctly.

- **Fix size:** medium: count over all rows, or keep closed leads out before the limit; page the offers newest first.

- **Proof:** RUN for the count, fails with `the second lead goes to the other reseller`, both ids equal (tests/assign.rs:528). The offers page is read only.

```rust
#[tokio::test]
async fn r6a_open_leads_are_counted_past_five_hundred_old_ones() -> Result<()> {
    let world = ready().await?;
    let old = reseller(&world, "DE", "Berlin", "", "standard").await?;
    let one = reseller(&world, "TR", "Bursa", "", "standard").await?;
    let two = reseller(&world, "TR", "Bursa", "", "standard").await?;
    world
        .handle
        .conn()
        .query(
            "FOR $n IN 0..500 {
                 CREATE type::record('dealer_lead', string::concat('00OLD', <string>$n)) SET
                     dealer = type::record('dealer', $dealer), country = 'DE',
                     how = 'place', state = 'accepted', declined = [], version = 1;
             };",
        )
        .bind(("dealer", old))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let (first, second) = (fresh(), fresh());
    let a = offer(&world, &first, "TR", "Bursa", "").await?;
    let b = offer(&world, &second, "TR", "Bursa", "").await?;
    assert!([&one, &two].contains(&&a.dealer));
    assert_ne!(a.dealer, b.dealer, "the second lead goes to the other reseller");
    Ok(())
}
```

- **Confidence:** high

### 11. The portal's free times stop at 300 without a word

- **Where:** `src/modules/appointment/src/booking/portal.rs:141`

- **What happens:** The help and the screen promise the free times of the next two weeks. With 15-minute times from 09:00 to 17:00 the list ends on the tenth day; with 5-minute times it ends on the fourth. With several types, the later ones lose their times on the last day. Nothing says there are more.

- **Code:**

```rust
open.truncate(300);
open.sort_by_key(|slot| slot.starts_at);
Ok(open)
```

- **Tried to refute:** The limit is in the function's comment, not on the screen, and the answer has no next page. Searching for a day does reach later ones, for a customer who guesses to.

- **Fix size:** medium: page the list, or ask for the day.

- **Proof:** RUN, fails with `300 times offered`, `left: Some("2026-10-23") right: Some("2026-10-27")` (tests/rules.rs:775).

```rust
#[tokio::test]
async fn r6a_the_portal_offers_the_next_two_weeks() -> Result<()> {
    let (db, handle, olga, customer) = r6a_world().await?;
    booking::set_settings(
        &olga,
        SettingsChange {
            id: None,
            version: 0,
            portal_on: Some(true),
            cancel_hours: None,
        },
    )
    .await?;
    booking::create_type(&olga, kind_of("Drop-off", 15, "09:00", "17:00")).await?;
    let portal = through_the_portal(&db, &handle, &customer).await?;
    let open = booking::portal_slots(&portal, SlotFilter::default()).await?;
    let last = open.iter().map(|slot| slot.day.as_str()).max();
    assert_eq!(last, Some("2026-10-27"), "{} times offered", open.len());
    Ok(())
}
```

- **Confidence:** high

### 12. A type that closes late is offered a time that ends after closing

- **Where:** `src/modules/appointment/src/booking/slots.rs:38`

- **What happens:** Open 20:00 to 23:30, 60 minutes: 23:00 is offered though it ends at midnight. The time of day wraps, 23:00 plus an hour is 00:00, and that is before 23:30. The help says a slot must end by closing time.

- **Code:**

```rust
while at + step <= closes && starts.len() < MOST_SLOTS {
    let local = day.and_time(at).format("%Y-%m-%dT%H:%M").to_string();
    if let Some(instant) = instant(&local, timezone) {
        starts.push((at.format("%H:%M").to_string(), local, instant));
    }
    let (next, wrapped) = at.overflowing_add_signed(step);
```

- **Tried to refute:** The wrap is noticed only after the start has been added. It takes a last slot that crosses midnight, so ordinary daytime hours are not affected.

- **Fix size:** small: use the overflowing addition for the check as well.

- **Proof:** RUN, fails with `left: ["20:00", "21:00", "22:00", "23:00"] right: ["20:00", "21:00", "22:00"]` (tests/rules.rs:754).

```rust
#[tokio::test]
async fn r6a_every_slot_ends_by_closing_late_in_the_evening() -> Result<()> {
    let (_db, _handle, olga, _customer) = r6a_world().await?;
    let kind = booking::create_type(&olga, kind_of("Late", 60, "20:00", "23:30"))
        .await?
        .row;
    let found = booking::slots(
        &olga,
        SlotFilter {
            kind: Some(kind.id),
            day: Some("2026-10-15".into()),
            query: None,
        },
        false,
    )
    .await?;
    let times: Vec<&str> = found.iter().map(|slot| slot.time.as_str()).collect();
    assert_eq!(times, ["20:00", "21:00", "22:00"]);
    Ok(())
}
```

- **Confidence:** high

### 13. An archived customer stays on the public partners page

- **Where:** `src/modules/sales/src/levels.rs:374`

- **What happens:** A customer marked public is still listed by level on the website after the partner is archived.

- **Code:**

```rust
FROM sale_customer_level
WHERE public = true
ORDER BY sequence, level_name, name",
```

- **Tried to refute:** The public reseller list does ask whether the partner is in use (`src/modules/dealers/src/directory.rs:33`); this list does not, and neither does the page that calls it. The mark can be taken off by hand.

- **Fix size:** small: leave out partners that are archived.

- **Proof:** RUN, fails with `names still on the public page`, `left: ["Deniz Su"] right: []` (tests/reading_6a.rs:283).

```rust
#[tokio::test]
async fn r6a_an_archived_customer_leaves_the_public_page() -> Result<()> {
    let world = rules::ready().await?;
    let list = levels::save_price_list(
        &world.ctx,
        PriceListChange {
            id: None,
            version: None,
            name: "Gold list".into(),
        },
    )
    .await?;
    let gold = levels::save_partner_level(
        &world.ctx,
        PartnerLevelChange {
            id: None,
            version: None,
            name: "Gold".into(),
            price_list: list.id,
            sequence: 1,
        },
    )
    .await?;
    levels::set_customer_level(
        &world.ctx,
        CustomerLevelChange {
            partner: world.customer.clone(),
            level: gold.id,
            public: true,
            version: None,
        },
    )
    .await?;
    assert_eq!(levels::partner_groups(&world.handle).await?.len(), 1);
    let partner = xlarge_module_partners::actions::get(&world.handle, &world.customer).await?;
    xlarge_module_partners::actions::archive(&world.handle, &partner.id, partner.version).await?;
    let shown: Vec<String> = levels::partner_groups(&world.handle)
        .await?
        .into_iter()
        .flat_map(|group| group.partners)
        .map(|row| row.name)
        .collect();
    assert_eq!(shown, Vec::<String>::new(), "names still on the public page");
    Ok(())
}
```

- **Confidence:** high

### 14. The accrued-revenue preview ignores the loyalty discount

- **Where:** `src/modules/sales/src/accrued.rs:18`, `src/modules/accounting/src/accrued.rs:222`

- **What happens:** What sales hands over for delivered, not invoiced orders has the unit price and the line's discount, not the order's loyalty discount. The preview for an order of 100.00 net with 10.00 net off shows 100.00; its invoice will be 90.00.

- **Code:**

```rust
pub unit_price: Decimal,
pub discount: Decimal,
pub credited: Decimal,
```

- **Tried to refute:** The invoice and the order's own totals both allocate the discount over the lines. Neither side of the accrual reads the field.

- **Fix size:** medium: hand each line its share and take it off in proportion.

- **Proof:** read only, no test was run: the figure is worked out in another module.

- **Confidence:** medium

### 15. The quote's help describes things no screen offers

- **Where:** `src/modules/sales/help/quote.en.md:22`

- **What happens:** It speaks of adding an optional line, filling a draft from a template, uploading and ordering extra PDF pages, and naming a sales team on the quote. No form or button does any of them. The printed quote also gives an optional line no mark: it shows a net that the total leaves out.

- **Code:**

```text
- An optional line is shown on the quote and stays out of the total until you or the customer add it. Making the order copies only the lines that are in the total.
- A quote template fills a draft's lines. Its note and how many days it stays valid are written onto the quote only when those are still empty.
- Extra PDF pages uploaded on a draft are appended to the printed quote, in the order you set. A sent quote keeps the pages it had.
```

- **Tried to refute:** Searched all screens and the web client for `include_line`, `apply_template`, `add_extra_page`, `order_extra_pages` and `assign_team`: none uses them. The actions exist, so the text is right about the system and wrong about the screen. Only the English help was read.

- **Fix size:** small for the text; medium for the forms. A column or note for optional lines on the printed quote is small.

- **Proof:** read only, no test was run: it compares a text with the screens.

- **Confidence:** high

### 16. The weighbridge list mixes grams and kilograms under one heading

- **Where:** `src/modules/weighbridge/surfaces/list.toml:149`

- **What happens:** A ticket is written in kilograms or grams. The list shows the net as a bare number with no unit, so 7,225 g stands beside 9,130 kg.

- **Code:**

```toml
[[components.columns]]
field = "net"
label = "weighbridge.field.net_kg"
format = "number"
```

- **Tried to refute:** The heading is just "Net". The unit is on the ticket's own screen.

- **Fix size:** small: a unit column.

- **Proof:** read only, no test was run: the gap is the absence of a column.

- **Confidence:** medium

## Findings: employees, trainings, feedback

Every test asserts the right behaviour and fails on main ded65fa.

### 17. A certificate renewed in time still rings as expired

- **Where:** `src/modules/trainings/src/courses.rs:655`, `src/modules/trainings/surfaces/records.toml:19`
- **What happens:** Somebody repeats a yearly training before the old certificate runs out, and the new completion is recorded on the screen. When the old day passes, the person and their manager are told that the certificate expired, the old record stands under Expired, and the year's figures count it as expired. Only `corrects` marks a record as replaced, and the form has no such field (the competence form has one).
- **Code:**
```
    let expired = "replaced_by = NONE AND expires_on != NONE AND expires_on < $today";
    let person = "employee.user != NONE";
    let manager = "employee.manager != NONE AND employee.manager.user != NONE";
```
- **Tried to refute:** The bell's condition, the list's filter and the figures look only at `replaced_by`; no event links a newer record of the same training. The help says that a wrong record cannot be replaced on screen yet, but says nothing about a renewal, and it promises a notice only after expiry.
- **Fix size:** medium: treat a newer record of the same person and training as the one that stands, or offer the record it renews on the form.
- **Proof:** RUN. `expired rows: 1, told: ["trainings.alert.expired"]`
```rust
#[tokio::test]
async fn a_certificate_renewed_in_time_does_not_ring_as_expired() -> Result<()> {
    let w = world().await?;
    fire(&w.mia).await?;
    courses::add_record(&w.mia, done(&w.ada_card, "2025-10-20")).await?;
    // Renewed ten days before the old one runs out, as the screen's form sends it.
    courses::add_record(&w.mia, done(&w.ada_card, "2026-10-10")).await?;
    w.db.advance_days(10);
    xlarge_platform::notify::evaluate(&w.mia).await?;
    let expired = courses::records(
        &w.mia,
        RecordFilter {
            standing: Some("expired".into()),
            ..RecordFilter::default()
        },
    )
    .await?;
    let bell = told(&w.handle, w.ada.actor()).await?;
    assert!(
        expired.rows.is_empty() && !bell.contains(&"trainings.alert.expired".to_string()),
        "expired rows: {}, told: {bell:?}",
        expired.rows.len()
    );
    Ok(())
}
```

- **Confidence:** high

### 18. A running contract cannot be ended on any screen, so a raise cannot be entered

- **Where:** `src/modules/employees/surfaces/contracts.toml:2`, `src/modules/employees/src/contracts.rs:686`
- **What happens:** The contract form starts at Open-ended. A second contract with the new wage is refused as overlapping until the first has an end day, and no screen calls `employees.end_contract`. The contract wage also takes precedence over the pay card, so the old wage goes on being paid. Payroll's own help (`src/modules/payroll/help/about.en.md:27`) tells people to enter the last day of a leaver's final contract.
- **Code:**
```
# Employment contracts (spec 178). The wage is whole kuruş. A later wage is a
# new row; an open one is ended, never changed.

```
- **Tried to refute:** Every surface of every module and the web client were searched: only the action, its words and tests name it. The contract table has no row action. The action works through the API or the assistant.
- **Fix size:** small: a form on the contracts screen that picks the contract and asks for the day.
- **Proof:** RUN (the refusal through the registry, the missing control by reading the shipped screens). `no screen ends the contract that is in the way`
```rust
#[tokio::test]
async fn a_raise_can_be_recorded_from_the_contracts_screen() -> Result<()> {
    let (registry, _handle, ctx, card) = world(Role::Manager).await?;
    let contract = |from: &str, wage: i64| json!({"employee": card, "startsOn": from, "kind": "open", "wageKurus": wage});
    registry
        .call(&ctx, "employees.add_contract", contract("2026-01-01", 3_000_000))
        .await?;
    let refused = registry
        .call(&ctx, "employees.add_contract", contract("2026-07-01", 4_000_000))
        .await
        .expect_err("the open one still runs");
    assert_eq!(refused.code, "employees.contract_overlaps");
    let _ = contracts::definitions();
    let ends = xlarge_module_employees::SURFACES
        .iter()
        .any(|(_, text)| text.contains("employees.end_contract"));
    assert!(ends, "no screen ends the contract that is in the way");
    Ok(())
}
```

- **Confidence:** high

### 19. Somebody who left cannot be found again, so Hire again cannot be reached

- **Where:** `src/modules/employees/surfaces/list.toml:9`, `src/modules/employees/src/actions/cards.rs:463`, `src/modules/employees/surfaces/card.toml:150`
- **What happens:** Hire again stands only on the card of somebody who has left. The employees list, the directory, the department's people and the reports all leave leavers out, and none can ask for them. The list's Left column can only ever be empty.
- **Code:**
```
    let mut filter = Vec::new();
    if !narrowed.include_archived {
        filter.push("archived = false");
    }
```
- **Tried to refute:** `employees.list` answers `includeArchived`; no screen sends it. Products, equipment, partners and tax rates got that filter in #451 and #452; employees did not. The accounts without a card list shows a leaver's open account, but its rows do not open the card.
- **Fix size:** small: the same `includeArchived` flag in the list's filter form (which today stands only when there are tags).
- **Proof:** RUN. `no screen asks for the people who left`
```rust
#[tokio::test]
async fn somebody_who_left_can_be_found_again_to_be_hired_again() -> Result<()> {
    let (registry, _handle, ctx, card) = world(Role::Manager).await?;
    registry
        .call(
            &ctx,
            "employees.leave",
            json!({"id": card, "version": 1, "leftAt": "2026-01-31"}),
        )
        .await?;
    let plain = registry.call(&ctx, "employees.list", json!({})).await?;
    assert_eq!(plain["rows"].as_array().map(Vec::len), Some(0));
    let asked = registry
        .call(&ctx, "employees.list", json!({"includeArchived": true}))
        .await?;
    assert_eq!(asked["rows"].as_array().map(Vec::len), Some(1));
    let asks = xlarge_module_employees::SURFACES
        .iter()
        .any(|(_, text)| text.contains("includeArchived"));
    assert!(asks, "no screen asks for the people who left");
    Ok(())
}
```

- **Confidence:** high

### 20. An outside learner never sees what a lesson says

- **Where:** `src/modules/trainings/src/outside/render.rs:80`
- **What happens:** A learner who joined or paid for a course on the site sees each lesson's title and a Done button. The words, the link, the PDF or the video are not on the page.
- **Code:**
```
        for lesson in &course.lessons {
            let name = escape(&lesson.title);
            if lesson.done {
                body.push_str(&format!("<li>{name}</li>"));
            } else {
```
- **Tried to refute:** `LessonShown.body` is read from the database and carried to the page, then not drawn. No other public page shows a lesson. The existing test checks only the title. PDF and video are not even read here. A course is opened on the site through the action, since no screen offers it yet.
- **Fix size:** small for text and links; medium for files, which need a door for an admitted learner.
- **Proof:** RUN. `the lesson's words are not on the page`
```rust
#[tokio::test]
async fn an_admitted_learner_can_read_the_lesson() -> Result<()> {
    let w = world().await?;
    let (_system, learner, _course) = an_open_course(&w).await?;
    let shown = outside::page(&w.handle, Some("c-1"), Some(&learner), "TRY").await?;
    let lesson = &shown.course.as_ref().expect("the course").lessons[0];
    assert_eq!(lesson.body.as_deref(), Some("Walk to the door."));
    let html = outside::html("en", &shown, None, None);
    assert!(html.contains("The way out"), "{html}");
    assert!(html.contains("Walk to the door."), "the lesson's words are not on the page");
    Ok(())
}
```
The helper `an_open_course` publishes a course with the text lesson "Walk to the door.", offers it free and lets a learner join.
- **Confidence:** high

### 21. Passing the next revision does not renew an expired competence

- **Where:** `src/modules/trainings/src/learning/sitting.rs:263`
- **What happens:** A course names a method and a training good for twelve months. A year later the person passes the new revision: the training record is new and valid, but the competence record stays expired, because any standing row for that person and method stops the new one from being written. The person sees a pass and nobody is told.
- **Code:**
```
                     LET $held = (SELECT VALUE id FROM competence_record
                         WHERE employee = type::record('employees', $card)
                           AND method = type::record('test_method', $method)
                           AND replaced_by = NONE
                         ORDER BY id LIMIT 1);
                     IF array::len($held) = 0 {{
```
- **Tried to refute:** The unique index on person and method (`schema.surql:376`) allows one standing row, so the old one has to be marked replaced, as a correction by hand does. The README says that a second pass of the same revision writes no second row; this is a different revision.
- **Fix size:** medium: write the new row and mark the old one replaced in the same transaction.
- **Proof:** RUN. `assertion `left == right` failed: and so is the competence, left: ["expired"], right: ["valid"]`
```rust
#[tokio::test]
async fn passing_the_next_revision_renews_the_competence() -> Result<()> {
    let w = world().await?;
    xlarge_platform::entitlement::grant(&w.db, "acme", "lab_methods", None, None).await?;
    w.handle
        .conn()
        .query(
            "DEFINE TABLE OVERWRITE test_method SCHEMALESS;
             CREATE test_method:ph1 SET code = 'PH-1', name = 'Acidity';",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    xlarge_platform::lookup::answer("lab_methods.by_id", by_id);
    let grant = identity::sign_in(&w.handle, "mia@example.com", "a long enough password").await?;
    let mia = Ctx::open(&w.db, &Store::in_memory(), "acme", &grant.token).await?;
    fire(&mia).await?;
    let course = a_course(&mia, Some("FIRE-1"), Some("ph1")).await?;
    pass(&w.ada, &course).await?;
    w.db.advance_days(400);
    publish(&mia, &course).await?;
    pass(&w.ada, &course).await?;
    let records = courses::records(&mia, RecordFilter::default()).await?;
    assert_eq!(records.rows[0].standing, "valid", "the training is renewed");
    let evidence = competence::list(&mia, EvidenceFilter::default()).await?;
    let standing: Vec<&str> = evidence
        .rows
        .iter()
        .map(|one| one.standing.as_str())
        .collect();
    assert_eq!(standing, ["valid"], "and so is the competence");
    Ok(())
}
```

- **Confidence:** high

### 22. A course put away stays somebody's late course, with no way to pass it

- **Where:** `src/modules/trainings/src/assign.rs:600`, `src/modules/trainings/src/learning.rs:370`
- **What happens:** After an assigned course is archived, it still stands as late in My training and the person and their manager are told it is overdue. Starting it is refused because it is archived. No action puts an assignment away, although the field exists, so a mistaken assignment stays too.
- **Code:**
```
    let overdue =
        "assignment.archived = false AND passed_now = false AND assignment.due_on < $today";
    let person = "employee.user != NONE";
```
- **Tried to refute:** The queries read `assignment.archived`, which nothing ever sets to true, and never `assignment.course.archived`. Archiving a course writes the course row alone.
- **Fix size:** small: leave out archived courses in the two bell rules and the three reads; an action that puts an assignment away is a second step.
- **Proof:** RUN. `left: (1, ["trainings.alert.course_overdue"]), right: (0, [])`
```rust
#[tokio::test]
async fn a_course_put_away_is_nobody_s_late_course() -> Result<()> {
    let w = world().await?;
    let course = a_course(&w.mia, None, None).await?;
    assign::assign(
        &w.mia,
        Assign {
            course: course.clone(),
            target: format!("person:{}", w.ada_card),
            due_on: "2026-10-16".into(),
            note: None,
        },
    )
    .await?;
    learning::archive(
        &w.mia,
        CourseAt {
            id: course.clone(),
            version: None,
        },
    )
    .await?;
    w.db.advance_days(10);
    let refused = learning::start(&w.ada, AttemptStart { course })
        .await
        .expect_err("a course put away is not sat");
    assert_eq!(refused.code, "trainings.course_archived");
    xlarge_platform::notify::evaluate(&w.mia).await?;
    let bell = told(&w.handle, w.ada.actor()).await?;
    let late = assign::my_training(&w.ada)
        .await?
        .iter()
        .filter(|one| one.late)
        .count();
    assert_eq!((late, bell), (0, Vec::<String>::new()));
    Ok(())
}
```

- **Confidence:** high

### 23. The bell rings about people who have left

- **Where:** `src/modules/trainings/src/courses.rs:657`, `src/modules/trainings/src/assign.rs:603`
- **What happens:** When a leaver's certificate expires or an assigned course passes its day, their former manager is told, and so is the leaver while their account is open. Course results also go on listing them as late.
- **Code:**
```
    let expired = "replaced_by = NONE AND expires_on != NONE AND expires_on < $today";
    let person = "employee.user != NONE";
    let manager = "employee.manager != NONE AND employee.manager.user != NONE";
```
- **Tried to refute:** Neither module closes the records or enrolments when somebody leaves, and no rule looks at `employee.archived`. Nothing in the README or tests says that it is meant.
- **Fix size:** small: `employee.archived = false` in the eight rules.
- **Proof:** RUN. `left: ["trainings.alert.course_overdue_theirs", "trainings.alert.expired_theirs"], right: []`
```rust
#[tokio::test]
async fn nobody_is_rung_about_somebody_who_left() -> Result<()> {
    let w = world().await?;
    fire(&w.mia).await?;
    courses::add_record(&w.mia, done(&w.ada_card, "2025-10-20")).await?;
    let course = a_course(&w.mia, None, None).await?;
    assign::assign(
        &w.mia,
        Assign {
            course,
            target: format!("person:{}", w.ada_card),
            due_on: "2026-10-16".into(),
            note: None,
        },
    )
    .await?;
    let version = xlarge_module_employees::actions::get(&w.handle, &w.ada_card)
        .await?
        .version;
    xlarge_module_employees::actions::leave(
        &w.handle,
        Leaving {
            id: w.ada_card.clone(),
            version,
            left_at: "2026-10-14".into(),
            leaving_reason: None,
        },
    )
    .await?;
    w.db.advance_days(10);
    xlarge_platform::notify::evaluate(&w.mia).await?;
    assert_eq!(told(&w.handle, w.mia.actor()).await?, Vec::<String>::new());
    Ok(())
}
```

- **Confidence:** medium: the behaviour is proved, the wish is inferred

### 24. What a position needs, and an hour's cost, have no screen

- **Where:** `src/modules/employees/surfaces/skills.toml:194`, `src/modules/employees/surfaces/skills.toml:221`, `src/modules/employees/src/actions/doors.rs:644`, `src/modules/employees/src/actions/doors.rs:786`
- **What happens:** The Skills screen shows What positions need and The gap. Both stay empty for good, because no screen calls `employees.set_position_skill`. No screen calls `employees.set_hour_cost` either, though project and manufacturing read that cost.
- **Code:**
```
[[components]]
id = "needs"
type = "Table"
parent = "needs_box"
rows = "/needs"
```
- **Tried to refute:** All surfaces and the web client were searched. Nothing is sown for either. The actions work through the API or the assistant.
- **Fix size:** small: two forms.
- **Proof:** RUN for the position's needs: `the needs and the gap tables have no way to be filled`. The hour's cost is read only.
```rust
#[test]
fn what_a_position_needs_can_be_entered_on_a_screen() {
    let sets = xlarge_module_employees::SURFACES
        .iter()
        .any(|(_, text)| text.contains("employees.set_position_skill"));
    assert!(sets, "the needs and the gap tables have no way to be filled");
}
```

- **Confidence:** high for the missing controls, medium on whether they were left out on purpose

### 25. Changing a skill's level erases its years, note and day

- **Where:** `src/modules/employees/src/skills.rs:381`
- **What happens:** Add or change a skill opens empty. Entering only the code and a new level clears the years of experience, the note and the assessment day saved before, without a word.
- **Code:**
```
                 employee = type::record('employees', $employee),
                 skill = type::record('skill', $skill), level = $level,
                 years = IF ($years ?? NONE) = NONE THEN NONE ELSE <decimal> $years END,
                 note = $note ?? NONE, assessed_on = $assessed ?? NONE,
                 version = (version ?? 0) + 1;",
```
- **Tried to refute:** The schema's comment says that a second save moves the level. Contract rule 17 says that an update writes only the fields named. The answer does not mention what was cleared.
- **Fix size:** small: keep what was not mentioned, clear on null.
- **Proof:** RUN. `left: None, right: Some("Trained abroad")`
```rust
#[tokio::test]
async fn moving_a_level_keeps_the_years_the_note_and_the_day() -> Result<()> {
    let (registry, handle, ctx, card) = world(Role::Manager).await?;
    registry
        .call(
            &ctx,
            "employees.set_skill",
            json!({"id": card, "version": 1, "skillCode": "HPLC", "level": 3, "years": "4.5",
                   "note": "Trained abroad", "assessedOn": "2026-01-15"}),
        )
        .await?;
    registry
        .call(
            &ctx,
            "employees.set_skill",
            json!({"id": card, "version": 1, "skillCode": "HPLC", "level": 4}),
        )
        .await?;
    let kept = skills::employee_skills(&handle, &card).await?;
    assert_eq!(kept[0].level, 4);
    assert_eq!(kept[0].note.as_deref(), Some("Trained abroad"));
    Ok(())
}
```

- **Confidence:** high

### 26. A correction leaves the wrong line on the resume

- **Where:** `src/modules/trainings/src/courses.rs:357`
- **What happens:** A training recorded with the wrong day is corrected. The person's resume keeps the wrong line and gets a second one, so one training stands there twice.
- **Code:**
```
    // A finished training lands on the person's résumé (spec 178), once:
    // the record's own id is the source, so a second pass writes no line.
    if let Err(err) = xlarge_module_employees::published::record_training(
        handle,
        &card,
        &made.row.title,
```
- **Tried to refute:** The source is the new record's own id, so the once-only check never sees the old line, and nothing takes the old line off. `employees.take_off_resume` has no screen. A correction is possible only through the action today.
- **Fix size:** small: on a correction, change or remove the line whose source is the corrected record.
- **Proof:** RUN. `left: [Some("2026-09-01"), Some("2026-08-01")], right: [Some("2026-08-01")]`
```rust
#[tokio::test]
async fn a_corrected_record_leaves_one_line_on_the_resume() -> Result<()> {
    let w = world().await?;
    fire(&w.mia).await?;
    let wrong = courses::add_record(&w.mia, done(&w.ada_card, "2026-09-01")).await?;
    let mut fixed = done(&w.ada_card, "2026-08-01");
    fixed.corrects = Some(wrong.row.id);
    courses::add_record(&w.mia, fixed).await?;
    let days: Vec<Option<String>> =
        xlarge_module_employees::skills::resume(&w.handle, &w.ada_card)
            .await?
            .into_iter()
            .map(|line| line.from_day)
            .collect();
    assert_eq!(days, [Some("2026-08-01".to_string())]);
    Ok(())
}
```

- **Confidence:** high

### 27. A pass cut off before its certificate never gets one

- **Where:** `src/modules/trainings/src/outside/quiz.rs:194`
- **What happens:** The attempt and the certificate are written in two transactions. If the second does not happen (a restart, a database error), the learner is shown as passed with no certificate, and handing in again answers the stored result without issuing it.
- **Code:**
```
    if let Some(existing) = attempt_of(ctx.handle(), learner, &revision).await? {
        let certificate = if existing.passed {
            certificate_code_for_attempt(ctx.handle(), &existing.id).await?
        } else {
            None
        };
```
- **Tried to refute:** `issue_certificate` is called only on the first sitting's path. No sweep or later read repairs it. The same kind of gap was closed for payments in #436.
- **Fix size:** small: write both in one transaction, or issue the missing one when a stored pass has none.
- **Proof:** RUN, with the state after the cut written directly. `a pass with no certificate for ever`
```rust
#[tokio::test]
async fn a_pass_cut_off_before_its_certificate_gets_one_on_the_next_visit() -> Result<()> {
    let w = world().await?;
    let (system, learner, course) = an_open_course(&w).await?;
    // The first transaction landed and the second did not.
    w.handle
        .conn()
        .query(
            "CREATE course_attempt SET learner = type::record('course_learner', $learner),
                 course = type::record('course', $course),
                 revision = (SELECT VALUE published FROM ONLY type::record('course', $course)),
                 answers = [0, 0, 0, 0, 0], score = 100, passed = true;",
        )
        .bind(("learner", learner.clone()))
        .bind(("course", course.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let again = outside::take_quiz(&system, &learner, &course, vec![0; 5], None).await?;
    assert!(again.passed);
    assert!(again.certificate.is_some(), "a pass with no certificate for ever");
    Ok(())
}
```

- **Confidence:** high for the state, low for how often

### 28. An outside certificate is dated by UTC, not by the workspace's day

- **Where:** `src/modules/trainings/src/outside/quiz.rs:367`, `src/modules/trainings/src/outside/quiz.rs:394`
- **What happens:** A learner in Istanbul who passes between midnight and three in the morning gets a certificate, a check page and a PDF with the day before.
- **Code:**
```
    Ok(rows.into_iter().next().map(|row| CertificateShown {
        name: row.name,
        course: row.course_title,
        date: row.issued_at.format("%Y-%m-%d").to_string(),
        code: row.code,
    }))
```
- **Tried to refute:** The two readers take a handle and no time zone. Staff records use `ctx.today()`. The midnight fix (#416) did not touch this file.
- **Fix size:** small: work the day out in the workspace's time zone, or store it when the certificate is issued.
- **Proof:** RUN. `left: "2026-01-04", right: "2026-01-05"`
```rust
#[tokio::test]
async fn a_certificate_says_the_workspace_s_day() -> Result<()> {
    let w = world().await?;
    let (system, learner, course) = an_open_course(&w).await?;
    outside::take_quiz(&system, &learner, &course, vec![0; 5], None).await?;
    // Half past midnight on the fifth in Istanbul.
    w.handle
        .conn()
        .query(
            "LET $was = (SELECT * FROM ONLY course_certificate LIMIT 1);
             CREATE course_certificate SET
                 attempt = (CREATE ONLY course_attempt SET learner = $was.learner,
                     revision = (SELECT VALUE revision FROM ONLY $was.attempt),
                     course = $was.course, score = 100, passed = true).id,
                 learner = $was.learner, course = $was.course, name = $was.name,
                 course_title = $was.course_title, code = 'abcdefabcdefabcd',
                 issued_at = d'2026-01-04T21:30:00Z';",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let shown = outside::certificate_by_code(&w.handle, "abcdefabcdefabcd")
        .await?
        .expect("the certificate");
    assert_eq!(shown.date, "2026-01-05");
    Ok(())
}
```

- **Confidence:** high

### 29. A field cannot be emptied, and the save says it worked

- **Where:** `src/modules/trainings/src/courses.rs:209`, `src/modules/employees/src/skills.rs:250`, `src/modules/trainings/src/learning.rs:279`
- **What happens:** Sending null for a training's validity, a skill's note, or a course's summary, training, method or standard moves the version and keeps the old value. A training given twelve months by mistake can never be made lasting, and its code cannot be used again.
- **Code:**
```
            "LET $done = (UPDATE type::record('training', $id)
                 SET title = $title ?? title, kind = $kind ?? kind,
                     hours = IF ($hours ?? NONE) = NONE THEN hours ELSE <decimal> $hours END,
                     validity_months = $months ?? validity_months,
                     version = version + 1
                 WHERE version = $version RETURN VALUE id);
```
- **Tried to refute:** Contract rule 17 asks for a third answer so that null clears. The skill's note is declared that way and the statement then drops it. The screens leave a blank box out, so only the API and the assistant meet it today.
- **Fix size:** small: `mentioned` fields and a flag for each, as `employees.update` does.
- **Proof:** RUN for the validity: `left: (2, Some(12)), right: (2, None)`, and for the skill's note: `left: String("Old words"), right: Null`. The course fields are read only.
```rust
#[tokio::test]
async fn a_training_s_validity_is_cleared_by_null() -> Result<()> {
    let w = world().await?;
    fire(&w.mia).await?;
    let id = courses::training(&w.handle, "FIRE-1").await?.id;
    let save = xlarge_module_trainings::actions::definitions()
        .into_iter()
        .find(|one| one.name == "trainings.update")
        .expect("the action");
    (save.handler)(
        w.mia.clone(),
        serde_json::json!({ "id": id, "version": 1, "validityMonths": null }),
    )
    .await?;
    let now = courses::training(&w.handle, "FIRE-1").await?;
    assert_eq!((now.version, now.validity_months), (2, None));
    Ok(())
}
```
```rust
#[tokio::test]
async fn a_skill_s_note_is_cleared_by_null() -> Result<()> {
    let (registry, _handle, ctx, _card) = world(Role::Manager).await?;
    let made = registry
        .call(
            &ctx,
            "employees.add_skill",
            json!({"code": "GC", "name": "Gas chromatography", "typeCode": "TECH", "note": "Old words"}),
        )
        .await?;
    let after = registry
        .call(
            &ctx,
            "employees.update_skill",
            json!({"id": made["id"], "version": made["version"], "note": null}),
        )
        .await?;
    assert_eq!(after["note"], serde_json::Value::Null, "{after}");
    Ok(())
}
```

- **Confidence:** high

### 30. A Turkish question kind in capitals becomes a scale

- **Where:** `src/modules/feedback/src/surveys.rs:313`
- **What happens:** A manager writes the Turkish word for a text or a choice question in capitals. The survey is made with a one to five scale instead, the kind word stays in the question, and a choice's options are shown to nobody. A survey's questions cannot be changed afterwards.
- **Code:**
```
/// A question's kind as a line names it, in the product's three languages.
fn kind_named(word: &str) -> Option<&'static str> {
    // turkish-on-purpose: the kind words a Turkish line is written with.
    match word.trim().to_lowercase().as_str() {
        "scale" | "ölçek" | "olcek" | "skala" => Some("scale"),
```
- **Tried to refute:** Rust lowers the dotted capital I to an i and a combining dot, and the plain capital I to a dotted i, so three of the Turkish words do not match. A line of unknown kind is a scale by design, so nothing is refused. The contract says to fold with the platform's own function for this reason.
- **Fix size:** small: use the platform's `fold_key`.
- **Proof:** RUN. `left: ["scale", "scale"], right: ["text", "choice"]`
```rust
#[test]
fn a_kind_in_capitals_is_the_same_kind() {
    // turkish-on-purpose: the module's own Turkish kind words, typed in capitals.
    let made = surveys::questions_of("METİN: Eklemek istediğiniz?\nSEÇİM: Hangi gün? | Pzt | Cum")
        .expect("two questions");
    let kinds: Vec<&str> = made.iter().map(|one| one.kind.as_str()).collect();
    assert_eq!(kinds, ["text", "choice"], "{made:?}");
}
```

- **Confidence:** high

### 31. A reviewer whose account is closed cannot be taken off

- **Where:** `src/modules/feedback/src/suggestions.rs:306`
- **What happens:** The owner closes somebody's account, then ticks No longer a reviewer. The answer is that there is nobody with that e-mail. The person stays on the Reviewers list, and reviews again if the account is reopened.
- **Code:**
```
    let user = xlarge_platform::identity::get_user(ctx.handle(), input.person.trim())
        .await
        .map_err(|_| AppError::not_found("feedback.no_such_person").on_field("person"))?;
    if matches!(user.state.as_str(), "disabled" | "deleted") {
        return Err(AppError::new("feedback.no_such_person").on_field("person"));
    }
```
- **Tried to refute:** The check stands before the statement and does not look at `remove`. The list goes on showing the person.
- **Fix size:** small: ask for an open account only when naming.
- **Proof:** RUN. `Err(AppError { code: "feedback.no_such_person", ... })`
```rust
#[tokio::test]
async fn a_reviewer_whose_account_is_closed_can_be_taken_off() -> Result<()> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    xlarge_platform::entitlement::grant(&db, "acme", "feedback", None, None).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_feedback::migrate(&handle).await?;
    for (email, role) in [("owner@acme.test", Role::Owner), ("rev@acme.test", Role::Operator)] {
        identity::create_user(
            &handle,
            NewUser {
                email: email.into(),
                name: email.into(),
                role,
                password: Some("a long enough password".into()),
            },
        )
        .await?;
    }
    let grant = identity::sign_in(&handle, "owner@acme.test", "a long enough password").await?;
    let owner = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    let ask = |remove: bool, version: i64| Reviewing {
        person: "rev@acme.test".into(),
        remove: Some(remove),
        version,
    };
    suggestions::set_reviewer(&owner, ask(false, 0)).await?;
    identity::set_state(&handle, "rev@acme.test", UserState::Disabled).await?;
    assert_eq!(suggestions::settings(&handle).await?.reviewers.len(), 1);
    let gone = suggestions::set_reviewer(&owner, ask(true, 1)).await;
    assert!(gone.is_ok(), "{gone:?}");
    Ok(())
}
```

- **Confidence:** high

### 32. An archived course or workplace cannot be brought back

- **Where:** `src/modules/trainings/src/learning.rs:370`, `src/modules/employees/src/contracts.rs:212`
- **What happens:** Archiving a course by mistake is final: there is no restore, saving is refused, and its code stays taken. A workplace is the same.
- **Code:**
```
pub async fn archive(ctx: &Ctx, at: CourseAt) -> Result<Vec<Course>> {
    if !is_admin(ctx) {
        return Err(AppError::forbidden("trainings.admin_only"));
    }
```
- **Tried to refute:** Contract rule 16: "An archive nobody can undo is a delete with extra steps." Trainings and positions have a restore. Archiving a workplace has no screen, so only the API meets that half.
- **Fix size:** small: `trainings.course_restore` and `employees.restore_workplace`.
- **Proof:** RUN for the course: `trainings.course_archive has no undo`. The workplace is read only.
```rust
#[test]
fn a_course_put_away_can_be_brought_back() {
    let there = xlarge_module_trainings::actions::definitions()
        .iter()
        .any(|one| one.name == "trainings.course_restore");
    assert!(there, "trainings.course_archive has no undo");
}
```

- **Confidence:** high

### 33. Two small limits in what is typed

- **Where:** `src/modules/trainings/src/competence.rs:187`, `src/modules/feedback/src/surveys.rs:344`
- **What happens:** A competence title is counted in bytes, so 120 accented letters are refused as longer than 200. A staff survey accepts the same option twice, and its results then count each answer under both; an open survey refuses it.
- **Code:**
```
        Some(title) if title.len() <= TITLE_MOST && !title.is_empty() => Some(title),
```
- **Tried to refute:** The other titles count characters. `open.rs` has the check for a repeated option and the staff form does not.
- **Fix size:** small: one line each.
- **Proof:** RUN. `120 letters of 200: Some(AppError { code: "trainings.title_too_long", ... })` and `Ok([Question { id: "q1", kind: "choice", text: "Which day?", options: ["Monday", "Monday"] }])`
```rust
#[tokio::test]
async fn a_competence_title_is_counted_in_letters() -> Result<()> {
    let w = world().await?;
    let made = competence::record(
        &w.mia,
        NewCompetence {
            employee: w.ada_card.clone(),
            method: None,
            title: Some("\u{e9}".repeat(120)),
            assessed_on: "2026-01-15".into(),
            expires_on: None,
            iso: None,
            note: None,
            file: None,
            corrects: None,
        },
    )
    .await;
    assert!(made.is_ok(), "120 letters of 200: {:?}", made.err());
    Ok(())
}
```
```rust
#[test]
fn a_choice_offered_twice_is_refused() {
    let made = surveys::questions_of("choice: Which day? | Monday | Monday");
    assert!(made.is_err(), "{made:?}");
}
```

- **Confidence:** high

## What was read

### sales, dealers, esign, appointment, weighbridge

The source, schema, module file, screens and English help of the five modules were read. Read in part: tests of sales and dealers (`assign.rs`), and the last lines of a few sales source files (`model.rs`, `orders/model.rs`, `subscriptions.rs`, `prices.rs`) and of dealers `orders.rs`. Not read: the Turkish and German help and wording. Only the callers needed for a finding were read in other modules.

### employees, trainings, feedback

- In full: src/, schema.surql, module.toml, surfaces/, the English help and the READMEs of the three modules, except as below.
- In part: tests/ (all names; bodies where a finding or a helper needed them), the end of trainings' module.toml, the last lines of employees' and trainings' READMEs, trainings' i18n (not read) and the last 50 lines of trainings' model.rs. The Turkish and German help and dictionaries were not read.
- Callers of what the modules publish were listed and only payroll's help, the public course pages and the payment engine's start were opened.

## Dropped

### sales, dealers, esign, appointment, weighbridge

- Dealer hold released on any issued invoice: an order takes only one invoice.
- Loyalty discount taken whole on a part delivery: the same reason.
- Subscription renewal limited to 100: it repeats until none is left.
- Appointment types cut at a page: every page is read.
- Dealer order limit "0" read as no limit: the text is counted as set.
- Dealer's remaining credit differs by the reader's companies: documented.
- Fixed price rule rounded to minor units: documented.
- Changing a quote's currency keeps line prices: the user's own edit, no promise otherwise.
- One order per quote even after a cancellation: documented.
- A document kind with no source in signing: documented.
- Setting a target replaces its rate: documented.
- An order line added while the order's currency changes: narrow, not proven.
- Weighbridge kilogram conversion: covered by existing tests.

### employees, trainings, feedback

- A staff card's trainings and evidence stop at 200 each: nobody comes near it, and the full lists page.
- A second pass of the same revision writes no new record even after expiry: the README says so.
- Survey results stop at 20,000 answers: the average is withheld on purpose and tested.
- A learner with a pending card payment who then picks a transfer gets the card page again: payment keeps one attempt per document; not followed further.
- A year's figures count certificates that expire later in the current year: the comment says "by its end".
- A course shows the latest score beside an earlier pass: documented as the latest score.
- Open survey answers cannot be read anywhere, and staff cannot open a PDF or video lesson from the course screen: seen while reading, not worked through.
- Pickers for publish, save and archive offer archived courses, which are refused with a clear message.
- Making a course, training or code twice at once: a unique index holds it.
- Leaving with four eyes and a day before the hiring day is refused only at approval: refused, not lost.
