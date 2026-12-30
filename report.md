# Modules 8: reading report

Modules: assets, documents, loyalty, payment, pos, procedures, recruitment, tax.

Read at `main` of yerly-tech/xlarge, commit `ded65fa73cc3f01a22df151e1992e71e11c2dc13` (2026-12-30). No product code was changed.

44 findings: 37 have a temporary test that states the right behaviour, was run and fails today; 7 were only read. Each entry says which, and names any part of it that was only read. A few turn on what was intended, and they say so. The temporary tests are quoted here and are not in the repository.

## In short

1. A sale on no table can never be sent to the kitchen (test run, high)
2. A line discount above the till's limit cannot be approved (test run, high)
3. A reversal that is refused half way leaves the sale reversed, its goods out and its money in the books (test run, high)
4. A table still open when the session closes is stuck for good (test run, high)
5. After a line is taken off, a new line never reaches the kitchen (test run, high)
6. A reversed sale gives neither the gift card's balance nor the points back (test run, high)
7. A sale with an invoice can be reversed, and the invoice stays paid (test run, high)
8. Splitting a bill loses the receipt discount on the part that moves (test run, high)
9. The kitchen screen shows the oldest tickets for ever, without quantities, and cannot move one on (test run, high)
10. Buy X get Y never works from the screen, ignores X, and leaves the VAT to pay (test run, high)
11. A code ignores its customer, its program's rules and a program put away (test run, high)
12. The session screen can be opened only once, so a till may not be closed again (read only, high)
13. A guest can order a product that varies without saying which (test run, high)
14. The credits screen shows its prices a hundred times too large (test run, high)
15. A failed or half-finished sale is on no list (test run, high)
16. A pending bank transfer cannot be confirmed on any screen (read only, high)
17. Asking PayTR by hand uses up the job's own turns (test run, high)
18. The till form lacks the discount limit, the name and closing the till (read only, high)
19. The customer display does not follow a discount (test run, high)
20. Part of a loyalty discount is lost when the last line is free (test run, high)
21. A Z report names the wrong last receipt after number 9999 (test run, high)
22. The codes screen's "Used on" column is always empty (read only, high)
23. Refusing a kiosk order says nothing of money already paid (read only, medium)
24. Recruitment: a rejection in any company but the first keeps no day, so the applicant is not erased and never reaches the talent pool (test run, high)
25. Recruitment: the nightly erasure uses the first company's keeping period for every company (test run, high)
26. Recruitment: a company added to the workspace gets no stages, so it can take no applicant (test run, high)
27. Documents: two people publish a version at once: both are told it worked, one version is lost, and the document can never be published again (test run, high)
28. Recruitment: sending a survey a second time kills the link already mailed and mails no new one (test run, high)
29. Recruitment: the link in the survey mail has no address (test run, high)
30. Documents: "My reading" keeps documents nobody can acknowledge any more (test run, high)
31. Assets: an emptied note is not cleared, and the screen says it was saved (test run, high)
32. Assets: retiring an asset on a day before a posted month hides that month, and the book value goes up (test run, high)
33. Recruitment: an interview on the calendar opens "There is no such applicant" (test run, high)
34. Tax: a load by per cent can pick a rate whose tax is a formula (test run, high)
35. Documents: an order goes to the printer only by its internal id (test run, high)
36. Documents: a second letter about the same thing is answered as sent, whatever its address (test run, medium)
37. Recruitment: a rejected applicant is mailed the job's survey (test run, medium)
38. Recruitment: the CV cannot be opened from any screen (read only, high)
39. Recruitment: an opening shows 500 applicants and does not say there are more (read only, high)
40. Procedures: Record the check and Complete are offered to people who may not use them (test run, high)
41. Documents: a document cannot be handed to all accountants or all owners (test run, high)
42. Documents: a chosen stock picture does not open its document (test run, high)
43. Documents: lists that stop without a word (test run, high)
44. Recruitment: a stage put away holds the applicants in it (test run, medium)

## Findings: loyalty, payment, pos

The tests below use the neighbours' helpers (`ready`, `a_sale_of`, `Road`) and small ones of their own (`on_a_table`, `one_more`, `cash`, `all_courses`, `a_code`, `present`). Each asserts the right behaviour and fails on main ded65fa.

### 1. A sale on no table can never be sent to the kitchen

- **Where:** `src/modules/pos/src/restaurant.rs:608`
- **What happens:** Press **Send to the kitchen** on a counter sale, an accepted kiosk order or the second bill of a split. None has a table. The press is refused with `db.invalid_value` and no ticket is made, although the button is shown on every draft (`surfaces/sale.toml`, `when = "/sale/draft"`).
- **Code:**
```rust
                     table = IF $table = NONE THEN NONE
                         ELSE type::record('pos_table', $table) END,
```
- **Tried to refute:** The missing table seems to be bound as null, which is not `NONE`, so the other branch runs; elsewhere the module writes `$local ?? NONE` for this. Every existing kitchen test has a table. The same test with a table gets its ticket.
- **Fix size:** small: treat null as no table
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8b_a_sale_on_no_table_is_sent_to_the_kitchen() -> Result<()> {
    let world = ready().await?;
    let sale = a_sale_of(&world, "1").await?;
    let sent = restaurant::send_to_kitchen(&world.owner, all_courses(&sale)).await;
    assert_eq!(
        sent.map(|tickets| tickets.len()).map_err(|err| err.code),
        Ok(1),
        "a counter or kiosk order never reaches the kitchen"
    );
    Ok(())
}
```
Failing line:
```
  left: Err("db.invalid_value")
 right: Ok(1)
```
- **Confidence:** high

### 2. A line discount above the till's limit cannot be approved

- **Where:** `src/modules/pos/src/approvals.rs:45`
- **What happens:** A cashier asks for 20% on one line, above the limit. The request goes to a manager. The manager's yes ends in `db.unexpected` and the line gets no discount. A receipt discount works.
- **Code:**
```rust
            } ELSE IF $at > 0 AND $at <= array::len(sold) {
                LET $changed = (UPDATE type::record('pos_sale', $input.sale) SET
                    sold[$at - 1].discount = <decimal>$input.percent,
                    version = version + 1
```
- **Tried to refute:** An effect is given `$input`, `$about` and `$decider`; `sold` alone names nothing there. The existing approval test asks for a receipt discount only.
- **Fix size:** small: read the lines of the sale the request names
- **Proof:** RUN
```rust
#[tokio::test]
async fn r9_a_line_discount_above_the_limit_is_given_on_a_yes() -> Result<()> {
    let world = ready().await?;
    let sale = a_sale_of(&world, "1").await?;
    world
        .handle
        .conn()
        .query(
            "CREATE approval_policy SET subject = 'pos.discount', from_amount = 0dec,
                 steps = ['manager']",
        )
        .await?
        .check()
        .map_err(AppError::from)?;
    let asking = counter::discount(
        &world.clerk,
        Discounting {
            id: sale.row.id.clone(),
            version: sale.row.version,
            scope: "line".into(),
            position: Some(1),
            percent: Some(d("20")),
        },
    )
    .await?;
    assert_eq!(asking["waiting"], true);
    let mut response = world
        .handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM approval_step")
        .await?;
    let steps: Vec<String> = response.take(0)?;
    let decided = xlarge_platform::approval::decide(
        &world.owner,
        &xlarge_module_pos::approvals::definitions(),
        &steps[0],
        "approved",
    )
    .await;
    let after = counter::sale(&world.clerk, &sale.row.id).await?;
    assert_eq!(
        after.row.lines[0].discount,
        Some(d("20")),
        "the yes was answered {:?}",
        decided.map(|_| "approved").map_err(|err| err.code)
    );
    Ok(())
}
```
Failing line:
```
assertion `left == right` failed: the yes was answered Err("db.unexpected")
  left: None
 right: Some(20)
```
- **Confidence:** high

### 3. A reversal that is refused half way leaves the sale reversed, its goods out and its money in the books

- **Where:** `src/modules/pos/src/counter/completion.rs:431`
- **What happens:** The sale is marked reversed in one transaction, then each line goes back to the shelf in its own, then the books are told in another. If the shelf refuses the goods (here a shelf that takes goods only when empty), the person sees an error, the sale already reads reversed, nothing came back, the books keep the money, and a second try is refused with `pos.not_completed`.
- **Code:**
```rust
        xlarge_module_stock::published::unsell(handle, &by, back, &today).await?;
```
- **Tried to refute:** Only the read-only case is asked first. No job or retry picks up a reversed sale. `resume_at` handles `completing` only. Completing was already made one transaction (`sale_moves`); reversing was not.
- **Fix size:** medium: put the state, the goods and the books in one transaction, as completing does
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8a_a_reversal_that_fails_leaves_the_sale_to_be_reversed_again() -> Result<()> {
    let world = ready().await?;
    let sale = a_sale_of(&world, "1").await?;
    let done = counter::complete(&world.clerk, cash(&sale)).await?;
    // The shelf takes goods only while it is empty.
    world
        .handle
        .conn()
        .query(
            "CREATE stock_storage_category:once SET name = 'Once', allow_new = 'empty';
             UPDATE stock_location SET storage_category = stock_storage_category:once,
                 version = version + 1 WHERE code = 'STOCK';",
        )
        .await?
        .check()
        .map_err(AppError::from)?;
    let before = on_the_shelf(&world.handle).await?;
    let refused = counter::reverse(
        &world.owner,
        Reversing {
            id: done.row.id.clone(),
            version: done.row.version,
            reason: "brought back".into(),
        },
    )
    .await
    .expect_err("the shelf takes nothing");
    let after = counter::sale(&world.owner, &done.row.id).await?;
    let mut response = world
        .handle
        .conn()
        .query(
            "SELECT VALUE payload.document FROM _outbox
             WHERE name = 'books.entry_due' AND payload.document CONTAINS 'cash_back'",
        )
        .await?;
    let books: Vec<String> = response.take(0)?;
    assert_eq!(on_the_shelf(&world.handle).await?, before);
    assert_eq!(
        after.row.state, "completed",
        "refused with {}, goods not back, books told {books:?}",
        refused.code
    );
    Ok(())
}
```
Failing line:
```
assertion `left == right` failed: refused with stock.shelf_not_empty, goods not back, books told []
  left: "reversed"
 right: "completed"
```
- **Confidence:** high

### 4. A table still open when the session closes is stuck for good

- **Where:** `src/modules/pos/src/counter/completion.rs:68`; `src/modules/pos/src/restaurant.rs:484`
- **What happens:** Close the session while a table has an open bill: nothing is said. In the next session the table opens the same bill (`open_order_of` looks for any draft on the table), and it cannot be completed because its own session is closed. There is no action that moves or cancels a draft, so the table can neither pay nor start a new order.
- **Code:**
```rust
    if late && !already_paid {
        return Err(AppError::new("pos.session_closed"));
    }
```
- **Tried to refute:** `till_session` is read-only in the schema and one open order per table is a unique index. `remove_sale` is not an action and takes only an empty draft. The close looks at completed sales only.
- **Fix size:** medium: refuse the close and name the open bills, or let the next session take the bill over
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8a_a_table_open_when_the_session_closed_can_still_pay() -> Result<()> {
    let world = ready().await?;
    let table = a_table(&world).await?;
    let order = restaurant::open_table(&world.owner, &table.id).await?;
    one_more(&world, &order, "1").await?;
    let session = counter::current_session(&world.owner, &world.till).await?.expect("open");
    let closed = counter::close_session(
        &world.owner,
        Closing {
            id: session.row.id.clone(),
            version: session.row.version,
            counted_cash: Decimal::ZERO,
            pin: None,
        },
    )
    .await;
    // Either the close says a table is open, or the next session can sell it.
    if closed.is_ok() {
        counter::open_session(
            &world.owner,
            NewSession { till: world.till.clone(), opening_cash: Some(Decimal::ZERO), pin: None },
        )
        .await?;
        let order = restaurant::open_table(&world.owner, &table.id).await?;
        let sold = counter::complete(&world.owner, cash(&order)).await;
        assert_eq!(
            sold.map(|sale| sale.row.state).map_err(|err| err.code),
            Ok("completed".to_string()),
            "the table's bill can never be closed"
        );
    }
    Ok(())
}
```
Failing line:
```
assertion `left == right` failed: the table's bill can never be closed
  left: Err("pos.session_closed")
 right: Ok("completed")
```
- **Confidence:** high

### 5. After a line is taken off, a new line never reaches the kitchen

- **Where:** `src/modules/pos/src/restaurant.rs:584`; `src/modules/pos/src/restaurant.rs:633`
- **What happens:** What was sent is remembered by line position. Send a dish, take it off the bill, add another: the new line stands in the old position and counts as sent. The screen answers that every line has already gone to the kitchen. A split shifts positions the same way.
- **Code:**
```rust
        if sent.contains(&view.position) || !view.line.confirmed {
            continue;
        }
```
- **Tried to refute:** `remove_line` and `split` do not look at the tickets and do not change them. The existing test covers only lines added at the end.
- **Fix size:** medium: give a line its own id and keep that on the ticket
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8b_a_line_added_after_one_was_taken_off_reaches_the_kitchen() -> Result<()> {
    let world = ready().await?;
    let sale = on_a_table(&world, "1").await?;
    assert_eq!(restaurant::send_to_kitchen(&world.clerk, all_courses(&sale)).await?.len(), 1);
    let sale = counter::remove_line(
        &world.clerk,
        LineGone { id: sale.row.id.clone(), version: sale.row.version, position: 1 },
    )
    .await?;
    let sale = one_more(&world, &sale, "2").await?;
    let sent = restaurant::send_to_kitchen(&world.clerk, all_courses(&sale)).await;
    assert_eq!(
        sent.map(|tickets| tickets.len()).map_err(|err| err.code),
        Ok(1),
        "the new line was never sent"
    );
    Ok(())
}
```
Failing line:
```
assertion `left == right` failed: the new line was never sent
  left: Err("pos.nothing_to_send")
 right: Ok(1)
```
- **Confidence:** high

### 6. A reversed sale gives neither the gift card's balance nor the points back

- **Where:** `src/modules/pos/src/counter/completion.rs:370`; `src/modules/loyalty/src/events.rs`
- **What happens:** A customer pays 200.00 of a sale with a gift card and earns points on the rest. The sale is reversed. The card stays 200.00 short and the points stay earned. A single-use code stays used.
- **Code:**
```rust
pub async fn reverse(ctx: &Ctx, reversing: Reversing) -> Result<Sale> {
```
- **Tried to refute:** The reversal writes no event at all, and loyalty listens to `pos.sale_completed` and `sales.order_confirmed` only. History has no kind for giving back. The README and the help do not say this is meant. A cancelled order looks the same by reading (no loyalty in its cancel).
- **Fix size:** medium: an event for the reversal, and a subscriber that gives back once
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8a_a_reversed_sale_gives_the_balance_and_the_points_back() -> Result<()> {
    let world = ready().await?;
    let gift = actions::add_program(&world.handle, program("gift_card")).await?;
    let points = actions::add_program(&world.handle, program("points")).await?;
    let mut cards = Vec::new();
    for (code, program, balance) in [("G-1", &gift.id, Some(50_000)), ("P-1", &points.id, None)] {
        cards.push(
            actions::issue_card(
                &world.handle,
                NewCard {
                    code: code.into(),
                    program: program.clone(),
                    partner: Some(world.customer.clone()),
                    kind: None,
                    points: None,
                    balance_kurus: balance,
                },
                Some(&world.user),
            )
            .await?,
        );
    }
    let sale = sale_of(&world, "2").await?;
    let mut part = present("G-1", "sale", &sale.row.id);
    part.amount_kurus = Some(20_000);
    actions::apply(&world.owner, part).await?;
    let done = paid(&world, &sale.row.id).await?;
    // What the subscriber of `pos.sale_completed` does.
    actions::earn(
        &world.owner,
        Earn { card: "P-1".into(), document_kind: "sale".into(), document: done.row.id.clone() },
    )
    .await?;
    counter::reverse(
        &world.owner,
        Reversing {
            id: done.row.id.clone(),
            version: done.row.version,
            reason: "brought back".into(),
        },
    )
    .await?;
    // Every subscriber works from the outbox: it has no word of the reversal.
    let mut response = world
        .handle
        .conn()
        .query("SELECT VALUE name FROM _outbox WHERE string::starts_with(name, 'pos.')")
        .await
        .map_err(xlarge_platform::AppError::from)?;
    let told: Vec<String> = response.take(0).map_err(xlarge_platform::AppError::from)?;
    let gift = actions::card(&world.handle, &cards[0].id).await?;
    let points = actions::card(&world.handle, &cards[1].id).await?;
    assert_eq!(
        (gift.balance_kurus, points.points),
        (50_000, 0),
        "balance and points as before the sale; told: {told:?}"
    );
    let _ = Decimal::ZERO;
    Ok(())
}
```
Failing line:
```
assertion `left == right` failed: balance and points as before the sale; told: ["pos.sale_completed"]
  left: (30000, 40)
 right: (50000, 0)
```
- **Confidence:** high

### 7. A sale with an invoice can be reversed, and the invoice stays paid

- **Where:** `src/modules/pos/src/counter/completion.rs:373`; `src/modules/pos/src/counter/drafts.rs` (`invoice`)
- **What happens:** Make an invoice from a sale, then reverse the sale. The goods and the money come out of the books, and the invoice still stands, paid in full by a sale that no longer counts. The posting run posts nothing for such an invoice, so nothing corrects it.
- **Code:**
```rust
    if !now.reversible {
        return Err(AppError::new("pos.not_completed"));
    }
```
- **Tried to refute:** Nothing in the reversal looks for an invoice; `pos_sale` on the invoice is read only to call it paid. The test uses the draft; an issued one was not tried.
- **Fix size:** medium: refuse the reversal while an invoice names the sale, and say which one
- **Proof:** RUN
```rust
#[tokio::test]
async fn r9_an_invoiced_sale_is_not_reversed_under_its_invoice() -> Result<()> {
    let world = ready().await?;
    let customer = xlarge_module_partners::actions::create(
        &world.handle,
        serde_json::from_value(serde_json::json!({
            "name": "Deniz Su", "kind": "customer", "taxNumber": "1234567890",
        }))
        .expect("a partner"),
    )
    .await?;
    let sale = counter::open(
        &world.clerk,
        NewSale { till: world.till.clone(), partner: Some(customer.id) },
    )
    .await?;
    let sale = one_more(&world, &sale, "1").await?;
    let sold = counter::complete(&world.clerk, cash(&sale)).await?;
    xlarge_platform::entitlement::grant_in(
        &world.owner.platform().await?,
        "acme",
        "invoice",
        None,
        None,
    )
    .await?;
    let grant = xlarge_platform::identity::sign_in(
        &world.handle,
        "owner@example.com",
        "a long enough password",
    )
    .await?;
    let owner = xlarge_platform::context::Ctx::open(
        &world.db,
        &xlarge_platform::files::Store::in_memory(),
        "acme",
        &grant.token,
    )
    .await?;
    let made = counter::invoice(&owner, &sold.row.id).await?;
    let reversed = counter::reverse(
        &owner,
        Reversing {
            id: sold.row.id.clone(),
            version: sold.row.version,
            reason: "brought back".into(),
        },
    )
    .await;
    if reversed.is_ok() {
        let left = xlarge_module_invoice::invoices::get(&world.handle, &made.invoice).await;
        let left = left.map(|invoice| (invoice.payment_state.clone(), invoice.gross));
        assert!(left.is_err(), "the sale is undone and its invoice stands: {left:?}");
    }
    Ok(())
}
```
Failing line:
```
the sale is undone and its invoice stands: Ok(("paid", 120.00))
```
- **Confidence:** high

### 8. Splitting a bill loses the receipt discount on the part that moves

- **Where:** `src/modules/pos/src/restaurant.rs:805`
- **What happens:** A bill of 324.00 after 10% off is split in two. The two bills come to 348.00: the new one has no discount.
- **Code:**
```rust
                 cashier = $src.cashier,
```
- **Tried to refute:** The comment above the function says the two bills together are what the one was. The existing test has no discount.
- **Fix size:** small: carry the discount and its product to the new bill
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8a_two_bills_of_a_discounted_one_come_to_it() -> Result<()> {
    let world = ready().await?;
    a_limit(&world).await?;
    let sale = a_sale_of(&world, "1").await?;
    let sale = one_more(&world, &sale, "2").await?;
    let sale = ten_off(&world, &sale).await?;
    let split = restaurant::split(
        &world.owner,
        Splitting { id: sale.row.id.clone(), version: sale.row.version, positions: vec![2] },
    )
    .await?;
    assert_eq!(split.original.gross + split.split.gross, sale.gross);
    Ok(())
}
```
Failing line:
```
assertion `left == right` failed
  left: 348.00
 right: 324.00
```
- **Confidence:** high

### 9. The kitchen screen shows the oldest tickets for ever, without quantities, and cannot move one on

- **Where:** `src/modules/pos/src/restaurant.rs:674`; `src/modules/pos/src/restaurant.rs:708`, `src/modules/pos/surfaces/kitchen.toml:10`
- **What happens:** The list is oldest first, 50 to a page, and leaves out only cancelled tickets. After 50 served ones a new ticket is not on the first page. The screen has no control for `pos.advance_ticket`, so tickets stay new. The dishes column shows names only: three soups read as "soup".
- **Code:**
```rust
    let mut conditions: Vec<&'static str> = vec!["state != 'cancelled'"];
```
- **Tried to refute:** No screen names `pos.advance_ticket` or `pos.set_course`. The quantity is on the row (`lines`), and the model says the list cannot draw it.
- **Fix size:** medium: leave served tickets out, add the quantity to the text, add the buttons
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8b_the_kitchens_first_page_has_the_new_ticket() -> Result<()> {
    let world = ready().await?;
    let sale = on_a_table(&world, "3").await?;
    world
        .handle
        .conn()
        .query(
            "FOR $id IN $ids {
                 CREATE type::record('pos_kitchen_ticket', $id) SET sale = type::record('pos_sale', $sale),
                     course = 'main', state = 'served', lines = []
             };",
        )
        .bind(("sale", sale.row.id.clone()))
        .bind(("ids", (0..50).map(|_| xlarge_platform::ids::new_id()).collect::<Vec<_>>()))
        .await?
        .check()
        .map_err(AppError::from)?;
    let new = restaurant::send_to_kitchen(&world.clerk, all_courses(&sale)).await;
    let new = new?.remove(0);
    let page = Page { limit: Some(50), ..Page::default() };
    let listed = restaurant::tickets(&world.handle, page, TicketFilter::default()).await?;
    assert!(
        listed.rows.iter().any(|row| row.id == new.id),
        "{} rows, {} of them served, and not the new one",
        listed.rows.len(),
        listed.rows.iter().filter(|row| row.state == "served").count()
    );
    Ok(())
}
```
Failing line:
```
50 rows, 50 of them served, and not the new one
```
```rust
#[tokio::test]
async fn r8b_a_ticket_says_how_many() -> Result<()> {
    let world = ready().await?;
    let sale = on_a_table(&world, "3").await?;
    restaurant::send_to_kitchen(&world.clerk, all_courses(&sale)).await?;
    let listed =
        restaurant::tickets(&world.handle, Page::default(), TicketFilter::default()).await?;
    assert!(
        listed.rows[0].dishes.contains('3'),
        "three were ordered, the kitchen reads {:?}",
        listed.rows[0].dishes
    );
    Ok(())
}
```
Failing line:
```
three were ordered, the kitchen reads "Filter paper"
```
- **Confidence:** high

### 10. Buy X get Y never works from the screen, ignores X, and leaves the VAT to pay

- **Where:** `src/modules/loyalty/src/actions/document.rs:131`; `src/modules/loyalty/surfaces/programs.toml:55`; the shop has the same sum in `src/apps/server/src/coupon_port.rs`
- **What happens:** The form offers the kind but has no product, bought or free quantity, and a program cannot be given them later, so every code of it is refused with `loyalty.no_product`. Made through the API, the code gives the free item to somebody who bought one of the two asked for, or none of that product. The free item is taken off at its price before VAT from a total with VAT: three at 120.00 come to 260.00, not 240.00.
- **Code:**
```rust
                let qty = Decimal::from(program.get_qty.max(1));
                minor_of(xlarge_platform::formula::multiply(price, qty)?, places)?
```
- **Tried to refute:** `buy_qty` is stored and never read (searched in the whole source).
- **Fix size:** medium: three fields, the check on the lines, the amount with VAT, here and in the shop
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8a_buy_two_get_one_needs_the_two() -> Result<()> {
    let world = ready().await?;
    let mut asked = program("buy_x_get_y");
    asked.product = Some(paper(&world).await?);
    let made = actions::add_program(&world.handle, asked).await?;
    actions::issue_code(&world.handle, a_code("B2G1", &made.id, None)).await?;
    let sale = sale_of(&world, "1").await?;
    let applied = actions::apply(&world.owner, present("B2G1", "sale", &sale.row.id)).await;
    assert!(
        applied.is_err(),
        "one was bought of the two the program asks for: {:?}",
        applied.map(|a| (a.gross_before, a.gross_after))
    );
    Ok(())
}
```
Failing line:
```
one was bought of the two the program asks for: Ok((120.00, 20.00))
```
```rust
#[tokio::test]
async fn r8a_the_free_one_costs_nothing() -> Result<()> {
    let world = ready().await?;
    let mut asked = program("buy_x_get_y");
    asked.product = Some(paper(&world).await?);
    let made = actions::add_program(&world.handle, asked).await?;
    actions::issue_code(&world.handle, a_code("B2G1", &made.id, None)).await?;
    let sale = sale_of(&world, "3").await?;
    let applied = actions::apply(&world.owner, present("B2G1", "sale", &sale.row.id)).await?;
    assert_eq!(applied.gross_before, d("360.00"));
    assert_eq!(applied.gross_after, d("240.00"), "two paid for, VAT included");
    Ok(())
}
```
Failing line:
```
assertion `left == right` failed: two paid for, VAT included
  left: 260.00
 right: 240.00
```
- **Confidence:** high

### 11. A code ignores its customer, its program's rules and a program put away

- **Where:** `src/modules/loyalty/src/actions/document.rs:110`; `src/modules/loyalty/schema.surql:48`
- **What happens:** A code issued for one customer takes money off another's quote. A minimum-spend rule is saved and never asked. Codes of a program that was put away still work.
- **Code:**
```rust
        if !code.active {
            return Err(AppError::new("loyalty.code_inactive").on_field("code"));
        }
        if code.single_use && code.used_on.is_some() {
            return Err(AppError::new("loyalty.code_used").on_field("code"));
        }
```
- **Tried to refute:** Nothing reads `loyalty_rule` except its own list. `apply` reads neither `code.partner` nor `program.active`. Whether a customer on a code is meant as a limit is not written down; the other two are plain.
- **Fix size:** medium: three checks in `apply`, and the same in the shop's answer
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8a_a_customers_own_code_is_theirs() -> Result<()> {
    let world = ready().await?;
    let made = actions::add_program(&world.handle, program("discount")).await?;
    let other = xlarge_module_partners::actions::create(
        &world.handle,
        serde_json::from_value(serde_json::json!({ "name": "Ada", "kind": "customer" }))
            .expect("a partner"),
    )
    .await?
    .id;
    actions::issue_code(&world.handle, a_code("ADAS", &made.id, Some(other))).await?;
    let quote = quote(&world, "TKF-8A-2", "1000").await?;
    let applied = actions::apply(&world.owner, present("ADAS", "quote", &quote)).await;
    assert!(applied.is_err(), "the quote is another customer's");
    Ok(())
}
```
Failing line:
```
the quote is another customer's
```
```rust
#[tokio::test]
async fn r8a_a_minimum_spend_is_asked() -> Result<()> {
    let world = ready().await?;
    let made = actions::add_program(&world.handle, program("discount")).await?;
    actions::add_rule(
        &world.handle,
        NewRule {
            program: made.id.clone(),
            name: "From 5000".into(),
            kind: "min_spend".into(),
            min_spend_kurus: Some(500_000),
            points: None,
            percent: None,
        },
    )
    .await?;
    actions::issue_code(&world.handle, a_code("BIG", &made.id, None)).await?;
    let quote = quote(&world, "TKF-8A-1", "1000").await?;
    let applied = actions::apply(&world.owner, present("BIG", "quote", &quote)).await;
    assert!(applied.is_err(), "1200.00 is under the 5000.00 minimum");
    Ok(())
}
```
Failing line:
```
1200.00 is under the 5000.00 minimum
```
```rust
#[tokio::test]
async fn r8a_a_program_put_away_gives_nothing() -> Result<()> {
    let world = ready().await?;
    let made = actions::add_program(&world.handle, program("discount")).await?;
    actions::issue_code(&world.handle, a_code("OLD", &made.id, None)).await?;
    actions::change_program(
        &world.handle,
        ProgramChange {
            id: made.id.clone(),
            version: made.version,
            name: None,
            active: Some(false),
        },
    )
    .await?;
    let quote = quote(&world, "TKF-8A-3", "1000").await?;
    let applied = actions::apply(&world.owner, present("OLD", "quote", &quote)).await;
    assert!(applied.is_err(), "the program was put away");
    Ok(())
}
```
Failing line:
```
the program was put away
```
- **Confidence:** high for the rule and the program, medium for the customer

### 12. The session screen can be opened only once, so a till may not be closed again

- **Where:** `src/modules/pos/src/actions.rs:329`; `src/modules/pos/surfaces/sales.toml` (form `open_session`)
- **What happens:** Opening a session leads to its screen, which is the only place with **Close the session**. Leave it, and no menu entry, list or button leads back. Opening again answers that the till already has an open session. The same form has no PIN box, so a person with a PIN on file is refused with `pos.pin_needed`.
- **Code:**
```rust
                        "screen": "screen:pos.session",
                        "about": { "id": opened.row.id },
```
- **Tried to refute:** Searched every screen, the menu, the web client and the refusal's text for the session screen; browser history or a kept address still works.
- **Fix size:** small to medium: a link from the till or the day's sales, and a PIN box
- **Proof:** read only, no test was run: the claim is about links that are not there; found by searching the screens and the web client.
- **Confidence:** high

### 13. A guest can order a product that varies without saying which

- **Where:** `src/modules/pos/src/published.rs:306`
- **What happens:** The QR menu and the kiosk list a product with sizes as one item. The order is taken with no size and at the bare price, without the size's extra. The till refuses the same code and asks which.
- **Code:**
```rust
async fn priced_lines(handle: &Handle, asked: &[GuestLine]) -> Result<Vec<GuestLineRow>> {
```
- **Tried to refute:** `add_line` refuses with `pos.pick_variant`; `priced_lines` never reads variants and `as_sold` writes `variant: None`.
- **Fix size:** medium: offer the variants on the menu, or leave such products out and refuse them
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8a_a_guest_is_not_sold_a_product_that_varies_as_itself() -> Result<()> {
    let world = ready().await?;
    crate::variants::shirt(&world).await?;
    let at_the_till = counter::open(
        &world.clerk,
        NewSale { till: world.till.clone(), partner: None },
    )
    .await?;
    let refused = counter::add_line(
        &world.clerk,
        NewLine {
            id: at_the_till.row.id.clone(),
            version: at_the_till.row.version,
            product: "TSHIRT".into(),
            qty: Decimal::ONE,
            price: None,
        },
    )
    .await
    .expect_err("the till asks which");
    assert_eq!(refused.code, "pos.pick_variant");
    let table = a_table(&world).await?;
    let ordered = xlarge_module_pos::published::guest_order(
        &world.handle,
        &table.qr_token,
        GuestOrderInput {
            lines: vec![GuestLine { sku: "TSHIRT".into(), qty: Decimal::ONE, course: None }],
            note: None,
        },
    )
    .await;
    assert!(ordered.is_err(), "taken with no size, at the bare price");
    Ok(())
}
```
Failing line:
```
taken with no size, at the bare price
```
- **Confidence:** high

### 14. The credits screen shows its prices a hundred times too large

- **Where:** `src/modules/payment/surfaces/credits.toml:62`; `src/modules/payment/surfaces/credits.toml:136`
- **What happens:** A package of 100 credits costs 100.00 lira (`amount_kurus: 10_000`) and is drawn as 10,000.00. The purchases table does the same. The buying form also asks for the number of credits and the provider as free text.
- **Code:**
```toml
field = "amount_kurus"
label = "payment.field.price"
format = "money"
```
- **Tried to refute:** In the web client `money` prints the number as it is and `kurus` divides it first (`src/apps/web/src/renderer.tsx:2499`). The amount sent to the provider is right; only the screen is wrong.
- **Fix size:** small: `format = "kurus"` twice
- **Proof:** RUN
```rust
/// `money` prints the number as it stands; `kurus` divides it by the
/// currency's places first.
#[test]
fn r8a_whole_minor_units_are_not_drawn_as_whole_units() {
    let text = include_str!("../surfaces/credits.toml");
    let lines: Vec<&str> = text.lines().collect();
    let mut wrong = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        if line.starts_with("field = \"amount") {
            let format = lines[at..].iter().find(|line| line.starts_with("format"));
            if format != Some(&"format = \"kurus\"") {
                wrong.push(format!("{}: {line} {format:?}", at + 1));
            }
        }
    }
    assert!(wrong.is_empty(), "drawn a hundred times too large: {wrong:?}");
}
```
Failing line:
```
drawn a hundred times too large: ["62: field = \"amount_kurus\" Some(\"format = \\\"money\\\"\")", "136: field = \"amountKurus\" Some(\"format = \\\"money\\\"\")"]
```
- **Confidence:** high; the test reads the screen file, the drawing itself was read, not run

### 15. A failed or half-finished sale is on no list

- **Where:** `src/modules/pos/src/counter/receipts.rs:18`
- **What happens:** A sale the shelf cannot cover keeps its number and reads failed. It is not in **Counter sales** of the day, and neither is one that stopped while completing, whose finish button is on its own screen.
- **Code:**
```rust
        vec!["(completed_on = $day OR (completed_on = NONE AND state = 'draft'))"];
```
- **Tried to refute:** Both have no `completed_on` and are not drafts, so neither half of the condition takes them. Opening the till finishes an interrupted one; a failed one keeps a number nobody can find.
- **Fix size:** small: take the two states in, by the day they were made
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8a_a_failed_sale_is_on_the_days_list() -> Result<()> {
    let world = ready().await?;
    let sale = a_sale_of(&world, "12").await?;
    counter::complete(&world.clerk, cash(&sale)).await.expect_err("five on the shelf");
    let failed = counter::sale(&world.clerk, &sale.row.id).await?;
    assert_eq!(failed.row.state, "failed");
    let filter: SaleFilter = serde_json::from_value(serde_json::json!({})).expect("a filter");
    let listed = counter::sales(&world.clerk, Page::default(), filter).await?;
    assert!(
        listed.rows.iter().any(|row| row.id == sale.row.id),
        "{:?} is on no list",
        failed.row.code
    );
    Ok(())
}
```
Failing line:
```
Some("SAT-2026-0001") is on no list
```
- **Confidence:** high

### 16. A pending bank transfer cannot be confirmed on any screen

- **Where:** `src/modules/payment/src/actions.rs:336`
- **What happens:** A shop cart, a course or an event paid by transfer stays pending until a person confirms it. No screen lists pending transfers or has `payment.confirm` or `payment.refund`, and the help does not say how.
- **Code:**
```rust
            name: "payment.confirm",
            permission: "payment.write",
            kind: ActionKind::Write,
            confirm: true,
            script_safe: false,
```
- **Tried to refute:** Searched every screen and the web client for both actions; only tests and the API call them. A person who types the transfer into bank or invoice does not move this payment.
- **Fix size:** medium: a list with a confirm button
- **Proof:** read only, no test was run: the claim is about a control that is not there.
- **Confidence:** high

### 17. Asking PayTR by hand uses up the job's own turns

- **Where:** `src/modules/payment/src/engine/paytr.rs:1200`; `src/modules/payment/src/engine/paytr.rs:991`
- **What happens:** Each press of the ask button counts as one of the eleven turns of every open order it reaches, also of pages opened a minute ago. After eleven presses the job never asks about them again, and a lost notice is found only when a person presses again. Until then the payer reads that we wait. A press also reaches only the 20 oldest open orders.
- **Code:**
```rust
                 asks = asks + 1, trouble = $trouble ?? NONE,
                 next_ask_at = IF $next = NULL OR $next = NONE { NONE } ELSE { <datetime>$next }
```
- **Tried to refute:** The README says a person may ask at any time beside the job. After its page has closed such an order is listed for a person, so it is late and not lost.
- **Fix size:** small: move the turn only when the job asks
- **Proof:** RUN
```rust
/// Asking by hand is beside the job's own turns.
#[tokio::test]
async fn r8a_a_person_who_asks_does_not_use_up_the_jobs_turns() -> Result<()> {
    let road = Road::open(false).await?;
    let began = Utc::now();
    road.at(began);
    road.start().await?;
    for _ in 0..11 {
        assert_eq!(road.ask().await?.waiting, 1);
    }
    // PayTR's page has closed and its books are ready: the job's turn.
    road.at(began + Duration::days(4));
    let machine = Ctx::system(&road.ready.db, &Store::in_memory(), "acme").await?;
    let came_to = stand_in_for_this_task(road.paytr.egress(), engine::paytr_ask(&machine)).await?;
    assert_eq!(came_to.asked, 1, "the job never asks about this order again");
    Ok(())
}
```
Failing line:
```
assertion `left == right` failed: the job never asks about this order again
  left: 0
 right: 1
```
- **Confidence:** high

### 18. The till form lacks the discount limit, the name and closing the till

- **Where:** `src/modules/pos/surfaces/tills.toml:81`
- **What happens:** The screen's own comment says a manager renames a till, closes it and opens it again here. The form has only the default per cent, the discount product and the SMS text. The help says a new till's limit is 0% and does not say it cannot be changed on screen, so every discount waits for an approval.
- **Code:**
```toml
id = "change"
type = "Form"
parent = "root"
dialog = true
icon = "settings"
title = "pos.action.update_till"
```
- **Tried to refute:** `TillChange` takes all three; the browser tests set the limit through the API.
- **Fix size:** small: three fields
- **Proof:** read only, no test was run: fields that are not in the file.
- **Confidence:** high

### 19. The customer display does not follow a discount

- **Where:** `src/modules/pos/src/counter/drafts.rs:691`
- **What happens:** The cashier gives 10% off. The second screen keeps the old total until another line is added. By reading, a tip and a loyalty code do the same.
- **Code:**
```rust
async fn apply_discount(
```
- **Tried to refute:** The screen follows `pos_display`, and only opening, adding, removing, splitting and completing write that row. No event in the schema does.
- **Fix size:** small: touch the display after each of these
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8a_the_customer_display_follows_a_discount() -> Result<()> {
    let world = ready().await?;
    a_limit(&world).await?;
    let sale = a_sale_of(&world, "1").await?;
    let shown = display::customer_display(&world.clerk, &world.till).await?;
    ten_off(&world, &sale).await?;
    let again = display::customer_display(&world.clerk, &world.till).await?;
    assert!(
        again.version > shown.version,
        "the total went {} to {} and the followed row did not move",
        shown.gross,
        again.gross
    );
    Ok(())
}
```
Failing line:
```
the total went 120.00 to 108.00 and the followed row did not move
```
- **Confidence:** high

### 20. Part of a loyalty discount is lost when the last line is free

- **Where:** `src/modules/pos/src/counter/drafts.rs:81`
- **What happens:** The rounding remainder goes to the last line. If that line costs nothing it is skipped, so the customer's card is charged 1.01 and the bill falls by 1.00.
- **Code:**
```rust
            let share = if at == last {
                taken - allocated
            } else {
                (taken * view.gross / gross)
                    .round_dp_with_strategy(places, RoundingStrategy::ToZero)
                    .min(taken - allocated)
```
- **Tried to refute:** A last line smaller than the remainder is cut the same way. `sales` spreads its own remainder differently (`loyalty_shares`).
- **Fix size:** small: use the shares `sales` works out
- **Proof:** RUN
```rust
#[tokio::test]
async fn r8a_all_of_a_loyalty_discount_is_taken() -> Result<()> {
    let line = |price: &str| -> Line {
        serde_json::from_value(serde_json::json!({
            "product": "p", "sku": "S", "name": "S", "qty": "1", "listPrice": price,
            "price": price, "vat": "KDV0", "rate": "0"
        }))
        .expect("a line")
    };
    let (_, net, vat) =
        counter::totals_with(&[line("1.00"), line("1.00"), line("0.00")], Decimal::ZERO, 101, 2);
    assert_eq!(net + vat, d("0.99"), "2.00 less 1.01");
    Ok(())
}
```
Failing line:
```
assertion `left == right` failed: 2.00 less 1.01
  left: 1.00
 right: 0.99
```
- **Confidence:** high; a minor unit or two

### 21. A Z report names the wrong last receipt after number 9999

- **Where:** `src/modules/pos/src/counter/sessions.rs:102`
- **What happens:** Numbers are padded to four digits and sorted as text, so SAT-2026-10000 comes before SAT-2026-9999. The kept report then names a wrong first or last receipt.
- **Code:**
```rust
    codes.sort();
```
- **Tried to refute:** The series is yearly for the whole workspace, so it needs ten thousand sales in a year. The Z report cannot be changed afterwards.
- **Fix size:** small: order by length and then text
- **Proof:** RUN
```rust
#[tokio::test]
async fn r9_the_last_receipt_of_a_report_is_the_last() -> Result<()> {
    let world = ready().await?;
    let first = a_sale_of(&world, "1").await?;
    counter::complete(&world.clerk, cash(&first)).await?;
    world
        .handle
        .conn()
        .query("UPDATE type::record('number_series', 'pos.sale') SET next = 9998")
        .await?
        .check()
        .map_err(AppError::from)?;
    let mut codes = Vec::new();
    for _ in 0..2 {
        let sale = a_sale_of(&world, "1").await?;
        let done = counter::complete(&world.clerk, cash(&sale)).await?;
        codes.push(done.row.code.expect("a number"));
    }
    let session = counter::current_session(&world.owner, &world.till).await?.expect("open");
    assert_eq!(session.row.last_code.as_ref(), codes.last(), "{codes:?}");
    Ok(())
}
```
Failing line:
```
assertion `left == right` failed: ["SAT-2026-9999", "SAT-2026-10000"]
  left: Some("SAT-2026-9999")
 right: Some("SAT-2026-10000")
```
- **Confidence:** high

### 22. The codes screen's "Used on" column is always empty

- **Where:** `src/modules/loyalty/surfaces/codes.toml:105`; `src/modules/loyalty/src/actions/cards.rs:228`
- **What happens:** Used codes are left out unless `includeUsed` is sent, and the screen does not send it. A spent code disappears, and a code for many uses never gets the date. The help asks "where is a code used" and there is no screen that answers.
- **Code:**
```toml
field = "used_on"
label = "loyalty.field.used_on"
format = "datetime"
```
- **Tried to refute:** The screen's query has a page size and nothing else; issuing a code writes no history either.
- **Fix size:** small: a filter, or show used codes
- **Proof:** read only, no test was run: two lines that contradict each other.
- **Confidence:** high

### 23. Refusing a kiosk order says nothing of money already paid

- **Where:** `src/modules/pos/src/restaurant.rs:953`
- **What happens:** A kiosk guest pays by the link before staff decide. Refusing the order changes only its state: nobody is told that it was paid, and nothing closes the link.
- **Code:**
```rust
pub async fn refuse_guest_order(ctx: &Ctx, input: GuestDecide) -> Result<GuestOrder> {
```
- **Tried to refute:** The refusal reads neither `payment` nor `link`, and the guest order's screen shows neither. Not checked: what the payer's page says after a refusal.
- **Fix size:** medium: look at the payment first, and say it has to be given back
- **Proof:** read only, no test was run: the payment road from the kiosk needs the server's wiring.
- **Confidence:** medium

## Findings: assets, documents, procedures, recruitment, tax

### 24. Recruitment: a rejection in any company but the first keeps no day, so the applicant is not erased and never reaches the talent pool

- **Where:** `src/modules/recruitment/src/hiring/applicants.rs:224`
- **What happens:** a manager of a second company rejects an applicant. The stage id there is `south:rejected`, the query compares with `rejected`, and `rejected_on` stays empty. The nightly erasure counts 30 days from that day, so the applicant's personal data stays until the opening closes and 30 days pass. If they consented to the pool, the pool does not list them either (`rejected_on != NONE`).
- **Code:**
```sql
SET stage = type::record('recruitment_stage', $to), reason = $reason ?? reason,
    rejected_on = IF $to = 'rejected' THEN $today ELSE rejected_on END,
```
- **Tried to refute:** `reject` passes `stage_id(&row.company, "rejected")`, which is `{company}:rejected` for every company but `the`. No event in the schema sets the field. The existing tests of rejection use the first company only.
- **Fix size:** small. Bind whether it is a rejection, or compare the stage's kind. Rows already rejected need their day from `applicant_move`.
- **Proof:** RUN. `company::proof_8b_a_rejection_in_the_second_company_keeps_its_day`
```rust
let gone = hiring::reject(ctx, rejecting(&ada)).await?;
assert_eq!(gone.row.rejected_on.as_deref(), Some("2026-11-20"), "company {}", gone.row.company);
```
`assertion left == right failed: company south / left: None / right: Some("2026-11-20")`
- **Confidence:** high

### 25. Recruitment: the nightly erasure uses the first company's keeping period for every company

- **Where:** `src/modules/recruitment/src/hiring/keeping.rs:90`
- **What happens:** the settings are per company. The nightly job is open to all companies and reads one setting, the first company's. If the first keeps 5 days and the second 30, the second's applicants are erased after 5 days and cannot be brought back. The other way round, a company that chose fewer days keeps people too long.
- **Code:**
```rust
let handle = ctx.handle();
let days = settings(handle).await?.keep_days;
let cutoff = (ctx.today().date - chrono::Duration::days(days))
```
- **Tried to refute:** the job is declared once (`src/lib.rs`, no input) and runs as the system. `settings` calls `write_company(handle, None)`, which is `the` for an open handle, and the select that follows covers all companies. The existing sweep test runs as a person of one company.
- **Fix size:** small to medium. Work out the cutoff per company.
- **Proof:** RUN. `company::proof_8b_the_nightly_sweep_reads_each_company_s_days`: first company set to 5, second left at 30, opening closed on 20 November, system sweep on 30 November.
```rust
let night = Ctx::system(&later, &Store::in_memory(), "acme").await?;
hiring::sweep(&night).await?;
assert!(!kept.row.erased, "erased 10 days on, where the company keeps 30");
```
`erased 10 days on, where the company keeps 30`
- **Confidence:** high

### 26. Recruitment: a company added to the workspace gets no stages, so it can take no applicant

- **Where:** `src/modules/recruitment/src/hiring/stages.rs:4`, called only from `src/modules/recruitment/src/lib.rs:146`
- **What happens:** the stages are per company, and are sown once when the module is granted, for the first company. In a company added later an opening can be written, but **Add an applicant** is refused with `recruitment.no_open_stage`, and a mail to the opening's address is not filed. A manager can add open stages by hand, but no screen or action can make that company's `hired` and `rejected` stages, which **Hire** and **Reject** need.
- **Code:**
```rust
xlarge_platform::seed::once(handle, "recruitment", || hiring::sow(handle)).await
```
- **Tried to refute:** `identity.add_company` calls no module. No other caller of `sow` exists outside tests; `tests/company.rs` calls it by hand for its second company. `add_stage` writes `kind = 'open'` only.
- **Fix size:** medium. Sow for each company at every start and when a company is added, or when its stages are first read.
- **Proof:** RUN. `company::proof_8b_a_company_added_later_has_stages`: adds company `north`, runs the module's `seed` again, adds an applicant there.
```rust
let added = hiring::add_applicant(&c, applicant(&made.id, "Ada")).await
    .map(|one| one.row.stage_kind).map_err(|err| err.code);
assert_eq!(added, Ok("open".to_string()));
```
`left: Err("recruitment.no_open_stage") / right: Ok("open")`. That Hire and Reject also fail after a stage is added by hand was only read.
- **Confidence:** high

### 27. Documents: two people publish a version at once: both are told it worked, one version is lost, and the document can never be published again

- **Where:** `src/modules/documents/src/documents.rs:408-412`
- **What happens:** the version is checked before the write, not in it. The second write puts the version now in force into the history, then its `UPDATE ... WHERE version` matches nothing and nothing is refused. The second person sees success and their version is gone. The history now holds a row for the version still in force, so every later publish hits the unique index on (document, revision). The same happens when a correction of the note or review date lands between the check and the write.
- **Code:**
```sql
UPDATE $document SET title = $title, reference = $reference ?? NONE,
    ...
WHERE version = $version;
```
- **Tried to refute:** `update` and `recall` in the same file check `array::len($changed) = 0` and throw `documents.stale`; `publish` does not. The schema's events run only on a row that is updated. A test for two changes at once exists for `update` only.
- **Fix size:** small. Do the update first or check it, as `update` does. Documents already stuck need the extra history row dealt with.
- **Proof:** (RUN) two tests, both failing in the first round of ten:
  `proof_8b::two_publishings_at_one_version_keep_one_and_refuse_the_other` publishes twice at one version, as the existing test does for `update`.
```rust
assert_eq!(outcomes, vec![Ok(()), Err("documents.stale".to_string())], "round {round}");
```
`assertion left == right failed: round 0 / left: [Ok(()), Ok(())] / right: [Ok(()), Err("documents.stale")]`
  `proof_8b::a_document_two_people_published_can_be_published_again` then publishes once more, alone: `left: Err("db.duplicate") / right: Ok(3)`
  The case of a correction landing in between was only read.
- **Confidence:** high

### 28. Recruitment: sending a survey a second time kills the link already mailed and mails no new one

- **Where:** `src/modules/recruitment/src/survey.rs:304-308`
- **What happens:** **send_survey** goes to every applicant who has not answered. For somebody already mailed it stores a new link digest, so the old link stops working. The new mail is about the same thing to the same address, so the outbox drops it as already queued. The answer still says it was sent. The applicant is left with a mail whose link opens nothing. The same follows when a stage sends the survey and somebody sends it again.
- **Code:**
```rust
let _ = outgoing::queue(ctx, Outgoing {
    kind: "recruitment.survey".into(),
    about: format!("applicant_survey:{}", applicant.id),
    address: email.clone(),
```
- **Tried to refute:** `src/platform/src/outgoing/outbox.rs` makes the key from kind, about and address, and answers `Ok(None)` on a duplicate. The result is thrown away here, a real failure to queue included. The existing tests use the secret `send` returns, not the one in the mail.
- **Fix size:** small. Name the send in `about` (its version), and report what was not queued.
- **Proof:** RUN. `survey_178::proof_8b_a_second_send_leaves_a_link_that_opens`: sends twice, then opens every link found in the outbox.
```rust
opens += usize::from(survey::open(&handle, &secret).await.is_ok());
...
assert!(opens > 0, "{} mail for two sends, and no link in it opens the survey", letters.len());
```
`1 mail for two sends, and no link in it opens the survey`
- **Confidence:** high

### 29. Recruitment: the link in the survey mail has no address

- **Where:** `src/modules/recruitment/src/survey.rs:302`
- **What happens:** the applicant's mail reads "Please answer a few questions here: /#survey=...". That is not a link anybody can open from a mail.
- **Code:**
```rust
let link = format!("/#survey={secret}");
```
- **Tried to refute:** the outbox stores the body as given. `src/platform/src/rating.rs` builds its mailed link from `mail::address_of`; this module does not.
- **Fix size:** small. Put `mail::address_of(ctx.tenant())` before it in the mail.
- **Proof:** RUN. `survey_178::proof_8b_the_mailed_link_has_an_address`, with the server's domain set.
```rust
assert!(letters[0].contains(&format!("{base}/#survey=")), "{}", ...);
```
`Thank you for applying. Please answer a few questions here: /`
- **Confidence:** high

### 30. Documents: "My reading" keeps documents nobody can acknowledge any more

- **Where:** `src/modules/documents/src/documents.rs:816`
- **What happens:** a person is handed version 1. Before they confirm it, version 2 is published, or the document is recalled. The row stays on **What I have to read** for good. The document's screen shows no **I have read it**, and after a new version the action itself answers `documents.not_yours_to_acknowledge`.
- **Code:**
```sql
WHERE person = type::record('app_user', $me) AND acknowledged_at = NONE
ORDER BY handed_at
```
- **Tried to refute:** `get_for` sets `to_acknowledge` only for the version in force of an active document, and `acknowledge` looks up the version in force. A reading row is never deleted (schema). No test covers a document republished or recalled after it was handed out.
- **Fix size:** small. List only readings of the version in force of an active document.
- **Proof:** (RUN) `proof_8b::my_reading_after_a_new_version_lists_only_what_can_be_acknowledged` and `proof_8b::my_reading_does_not_list_a_recalled_document`
```rust
for row in documents::my_reading(&world.reader).await?.rows {
    let done = documents::acknowledge(&world.reader, &row.id).await;
    assert!(done.is_ok(), "listed at version {}, refused: {}", ...);
}
```
`listed at version 1, refused: documents.not_yours_to_acknowledge`; for the recalled one, `left: 1 / right: 0`
- **Confidence:** high

### 31. Assets: an emptied note is not cleared, and the screen says it was saved

- **Where:** `src/modules/assets/src/model.rs:163-164`, `src/modules/assets/src/register.rs:282`
- **What happens:** a person clicks the note on an asset, empties it and presses Enter. The box closes as saved, the version moves, and the old note is still there. The same with an emptied salvage value (only read).
- **Code:**
```rust
#[serde(default)]
pub note: Option<String>,
...
.bind("set_note", change.note.is_some())
```
- **Tried to refute:** the client sends `null` for an emptied box (`src/apps/web/src/components/detail.tsx`), and `docs/module-contract.md` rule 17 asks for `wire::mentioned` for this reason. The change structs of documents and tax use it for such fields.
- **Fix size:** small. `Option<Option<String>>` through `wire::mentioned`, for the salvage value too.
- **Proof:** RUN. `rules::proof_8b_an_emptied_note_is_cleared`
```rust
serde_json::json!({ "id": ..., "version": ..., "note": null })
...
assert_eq!(answer["note"], serde_json::Value::Null, "the note is still there");
```
`left: String("Wrong note") / right: Null`
- **Confidence:** high

### 32. Assets: retiring an asset on a day before a posted month hides that month, and the book value goes up

- **Where:** `src/modules/assets/src/register.rs:338`, `src/modules/assets/src/plan.rs:188-193`
- **What happens:** the night job posts September on 1 October. On 5 October somebody records that the machine was retired on 28 September, which is an ordinary thing to do. It is accepted without a word. September's depreciation stays in the ledger, but the plan no longer shows it, and the asset's book value is 333.33 more than the books say. A retired asset is final, so nothing in the module corrects it.
- **Code:**
```rust
if until.as_deref().is_some_and(|until| month.as_str() >= until) {
    break;
}
```
- **Tried to refute:** `retire` checks only the day of acquisition. The event `fixed_asset_plan_kept_once_posted` guards cost, salvage, life, day and category, not the retirement. The existing test retires in the month after the last posted one.
- **Fix size:** small to refuse the day or show the posted months; medium to reverse the entry.
- **Proof:** RUN. `rules::proof_8b_a_retirement_does_not_hide_a_posted_month`
```rust
assert_eq!((shown, retired.listed.book_value), (told.len(), d("11666.67")), ...);
```
`left: (0, 12000) / right: (1, 11666.67)`
- **Confidence:** high that the screen and the books differ; which way to put it right is a decision

### 33. Recruitment: an interview on the calendar opens "There is no such applicant"

- **Where:** `src/modules/recruitment/src/depth.rs:414-415`
- **What happens:** a click on an interview in the month opens the applicant's screen with the interview's id.
- **Code:**
```sql
SELECT record::id(id) AS id, day, starts_at AS start, ends_at AS end,
       applicant.name AS title, 'screen:recruitment.applicant' AS screen,
```
- **Tried to refute:** `src/platform/src/calendar.rs` says an item's screen opens "about its id", and `src/apps/web/src/calendar.tsx:115` sends `{ id: item.id }`. Calibration gives the equipment's id for the equipment screen. `tests/depth_178.rs` asserts the interview's id, so that line has to change too. Interviews can be made only through the API or the assistant today.
- **Fix size:** small. `record::id(applicant) AS id`; two interviews of one person in a month then share an id, so check the grid's keys.
- **Proof:** RUN. `company::proof_8b_an_interview_on_the_calendar_opens_its_applicant`
```rust
let opened = hiring::applicant(&world.a, item["id"].as_str().expect("an id")).await...;
assert_eq!(opened, Ok("A applicant".to_string()));
```
`left: Err("recruitment.no_such_applicant") / right: Ok("A applicant")`
- **Confidence:** high

### 34. Tax: a load by per cent can pick a rate whose tax is a formula

- **Where:** `src/modules/tax/src/published.rs:77-84`
- **What happens:** `for_sale_at` and `for_purchase_at` take the first rate by code at that per cent. A rate with a formula also has a per cent. With `DEPOSIT` (20, formula `quantity * 2`) beside `KDV20`, an invoice brought in from another program at 20 per cent gets `DEPOSIT` on its lines. The invoice module works tax out by the formula where there is one.
- **Code:**
```sql
WHERE side = $side AND archived = false AND rate = <decimal> $rate
ORDER BY code LIMIT 1
```
- **Tried to refute:** the caller in `src/modules/erp_import/src/invoices.rs:397` uses the code it is given and does not look at the formula. A receipt read by the expense module uses the purchase twin; it keeps the code and the per cent, so the harm there is a wrong code.
- **Fix size:** small. `AND formula = NONE`.
- **Proof:** RUN. `rules::proof_8b_a_per_cent_never_finds_a_formula_rate`
```rust
assert_eq!((found.code.as_str(), found.formula), ("KDV20", None));
```
`left: ("DEPOSIT", Some("quantity * 2")) / right: ("KDV20", None)`. The wrong amount on a loaded invoice was only read.
- **Confidence:** high for the choice of rate, medium for how often it happens

### 35. Documents: an order goes to the printer only by its internal id

- **Where:** `src/modules/documents/surfaces/post.toml:133`, `src/modules/documents/src/post.rs:591`
- **What happens:** **Send an order to the printer** has a text box, **Confirmed order**, with the example "the confirmed order's id". Typing the number shown on the order (`SIP-...`) answers "That order is not in this workspace". No other screen sends an order to the printer.
- **Code:**
```toml
field = "order"
label = "documents.field.print_order"
input = "text"
```
- **Tried to refute:** `order_to_deliver` reads `type::record('sales_order', $id)` and nothing else. A search of all screens finds `documents.print_order` here only.
- **Fix size:** small to medium. A picker of confirmed orders.
- **Proof:** (RUN) `proof_8b::an_order_is_printed_by_its_number`
```rust
post::print_order(&world.owner, post::Printing { order: "SIP-NUMBERED".into() }).await
```
`left: Err("documents.print_order_missing") / right: Ok("print")`
- **Confidence:** high

### 36. Documents: a second letter about the same thing is answered as sent, whatever its address

- **Where:** `src/modules/documents/src/post.rs:550`
- **What happens:** a letter went to a wrong address. The person posts it again with the right address, by express. The answer is the first letter's row, a success. Nothing was sent and nothing says so.
- **Code:**
```rust
if let Some(kept) = stored(ctx, "letter", &about, &company).await? {
    return Ok(kept);
}
```
- **Tried to refute:** answering a repeated click with the first letter is deliberate and tested, but only for an identical request. The address is not kept on the row, so the difference cannot be seen later either.
- **Fix size:** medium. Keep a digest of the address and service, and send or refuse when they differ.
- **Proof:** (RUN) `proof_8b::a_letter_to_another_address_is_not_answered_with_the_first`
```rust
let first = post::post_letter(&world.owner, posting("Wrong Street 1", "standard")).await?;
if let Ok(second) = post::post_letter(&world.owner, posting("Right Street 2", "express")).await {
    assert_ne!(second.id, first.id, "answered with the first letter");
}
```
`assertion left != right failed: answered with the first letter`
- **Confidence:** medium, because once per subject may be what was meant

### 37. Recruitment: a rejected applicant is mailed the job's survey

- **Where:** `src/modules/recruitment/src/survey.rs:330-342`
- **What happens:** sending an opening's survey takes every applicant with an address who has not answered, the rejected and the hired too.
- **Code:**
```sql
WHERE opening = type::record('job_opening', $opening) AND erased = false
  AND email != NONE {READ_AND}
```
- **Tried to refute:** no filter on the stage here or in `send_one`. The summary says "its applicants who have not answered".
- **Fix size:** small. Only applicants in an open stage.
- **Proof:** RUN. `survey_178::proof_8b_a_rejected_applicant_is_not_sent_the_survey`; `mailed after the rejection / left: 1 / right: 0`
- **Confidence:** medium, because nothing in the text says whether it is meant

### 38. Recruitment: the CV cannot be opened from any screen

- **Where:** `src/modules/recruitment/surfaces/applicant.toml:165`
- **What happens:** a CV is uploaded with the applicant or arrives by mail. The applicant's screen neither names it nor offers a download.
- **Code:** the `details` rows end at `surveyAnsweredAt`; the word `cv` is not in the file.
- **Tried to refute:** searched every surface for `files.list` and for `shape=file` exports: none is about an applicant. Documents and expense have such an action of their own.
- **Fix size:** small to medium. An action that answers `printed.file` and a button, as `documents.file` does.
- **Proof:** read only, no test was run: it is something that is missing.
- **Confidence:** high

### 39. Recruitment: an opening shows 500 applicants and does not say there are more

- **Where:** `src/modules/recruitment/src/model.rs:48`
- **What happens:** the server answers `applicantsCursor` for the next page. The web client and the screen never read it, so the applicants after the 500th cannot be reached there.
- **Code:** `pub applicants_cursor: Option<String>,`
- **Tried to refute:** searched `src/apps/web/src`, `src/door` and the surfaces for `applicantsCursor`: only the module's own test uses it.
- **Fix size:** medium. A read of its own for the applicants, paged like any list.
- **Proof:** read only, no test was run: the server's page works, the gap is in the client.
- **Confidence:** high

### 40. Procedures: Record the check and Complete are offered to people who may not use them

- **Where:** `src/modules/procedures/surfaces/execution.toml:34` and `:63`, `src/modules/procedures/src/executions.rs:59`
- **What happens:** anybody who may write sees both on somebody else's run. They fill in the form and are refused with "Only the person who started the execution records its checks".
- **Code:** `when = "/execution/open"`
- **Tried to refute:** commit 6272535 gave Review and Approve their own flags for exactly this reason (`canReview`, `canApprove`); these two were left.
- **Fix size:** small. A flag that is true for the operator of an open run.
- **Proof:** RUN. `proof_8b_only_the_operator_is_offered_the_checks`; `assertion left == right failed: record / left: Some(Bool(true)) / right: Some(Bool(false))`
- **Confidence:** high; low harm

### 41. Documents: a document cannot be handed to all accountants or all owners

- **Where:** `src/modules/documents/surfaces/document.toml:209`
- **What happens:** **Or everybody who is** offers managers, operators and staff. The action takes any role.
- **Code:** `options = ["nobody", "everybody", "manager", "operator", "staff"]`
- **Tried to refute:** `Role::ALL` has five roles, and `hand` compares the role's name without a list of its own.
- **Fix size:** small. Two options and their words in three languages.
- **Proof:** (RUN) `proof_8b::the_hand_out_form_offers_every_role` compares the options with `Role::ALL`: `not offered: ["owner", "accountant"]`
- **Confidence:** high; low harm

### 42. Documents: a chosen stock picture does not open its document

- **Where:** `src/modules/documents/src/actions.rs:674`
- **What happens:** a click on a picture copies it and registers a document, and the screen stays where it was. A person who clicks again makes a second document.
- **Code:** `leading_to(&document, "documents.document", &document.row.id)`
- **Tried to refute:** every other call in the build passes `screen:...`, and `screenNext` in `src/apps/web/src/surface.tsx:1736` ignores a name without it.
- **Fix size:** small. `"screen:documents.document"`.
- **Proof:** (RUN) `stock::proof_8b_a_chosen_picture_opens_its_document`; `left: String("documents.document") / right: "screen:documents.document"`. That the client then stays where it was was only read.
- **Confidence:** high

### 43. Documents: lists that stop without a word

- **Where:** `src/modules/documents/src/post.rs:726` (50 letters and prints), `src/modules/documents/src/documents.rs:518` (1,000 folders, searched after the limit), `src/modules/documents/src/contracts.rs:141` (200 contracts on a partner's card)
- **What happens:** **Post and print** shows the last 50 sent and nothing leads to the rest. A folder after the thousandth by name cannot be found or chosen.
- **Code:** `AND {READ_IN} ORDER BY created_at DESC LIMIT 50`
- **Tried to refute:** none of the three answers a next cursor.
- **Fix size:** small to medium. The platform's page read.
- **Proof:** (RUN) `proof_8b::the_post_screen_shows_every_dispatch_or_says_there_are_more`: `Some(50) of 51 and no word of the rest`. `proof_8b::a_folder_after_the_thousandth_is_found`: 1,001 folders, a search for the last one: `left: 0 / right: 1`. The 200 contracts were only read.
- **Confidence:** high for the first, low harm for the other two

### 44. Recruitment: a stage put away holds the applicants in it

- **Where:** `src/modules/recruitment/src/hiring/stages.rs:160`
- **What happens:** `recruitment.archive_stage` accepts a stage with applicants in it. They can then be neither moved on nor hired, only rejected, until it is brought back. No screen puts a stage away or brings it back, so this comes from the API or the assistant.
- **Code:** `WHERE version = $version AND kind = 'open'`
- **Tried to refute:** `next_open` looks for the applicant's stage among those in use and answers "nowhere" when it is not there.
- **Fix size:** small. Refuse it while somebody is in it, or go on from its position.
- **Proof:** RUN. `rules::proof_8b_an_applicant_in_a_stage_put_away_can_go_on`; `stuck in screening`
- **Confidence:** medium

## What was read

### loyalty, payment, pos

In full: `src/`, `schema.surql`, `module.toml`, `surfaces/` and the English help of the three modules, except these, which were read in part: the last part of `payment/src/providers.rs` (the wrappers, the end of the status inquiry and its unit tests) and of `pos/src/lib.rs`, the start of `payment_transaction` rules in `payment/schema.surql`, `payment/src/paytr_fake.rs`, `payment/tests/` (only the PayTR road, credits and names of the rest), `pos/tests/` (the parts the findings touch) and `loyalty/tests/company.rs` (not read). The Turkish and German help and dictionaries were not read. Callers were searched, not read whole. The module contract was read in its first half only. No browser test was run.

### assets, documents, procedures, recruitment, tax

Read in full: `src/`, `module.toml`, `schema.surql` and `surfaces/` of the five modules, English help and dictionaries, and the tests of assets, procedures and tax. Not read in full: `documents/tests/folder_cycle.rs`, `recruitment/tests/alias_178.rs`, `page_178.rs`, `depth_178.rs` (the end), `company.rs` and `rules.rs` (parts); a few lines of `recruitment/schema.surql` around the interviewers' and interviews' tables; the Turkish and German help and dictionaries. Callers were read only at the calls named above.

## Dropped

### loyalty, payment, pos

- One pay link for each document, also after a part was paid another way: written down as a rule in the README.
- An order's prepayment takes only demo, transfer or iyzico: the code names the three on purpose.
- A purchase of credits left behind when its payment cannot be opened: the comment says it is kept first.
- The till's list of quick keys, stored cards and the public menu have no limit: they do not cut anything off.
- Points on a foreign currency's minor units: the rate is per minor unit of the document by design.
- The reward list offers rewards of other programs: they are refused by name.
- An empty draft left when two people open one table at once: read, small, no money in it.
- An offline sale is dated on the day it is sent: no text promises the other day.
- "Today" from the server clock: loyalty, payment and pos use the workspace's day everywhere it matters.
- Loyalty card top-up without a screen: the help says so.
- Hosted providers other than PayTR and iyzico: their start, refund and notice are not reached from the engine.

### assets, documents, procedures, recruitment, tax

- Assets, category picker searches the dictionary code: the picker has `option_prefix`, so it shows no search box.
- Assets, months before an asset was entered are never posted by the night job: the help says it reports the last full month, and a month can be posted by hand.
- Assets, job at 02:15 UTC: the month is taken from the workspace's own day, and a night too early is made good the next night.
- Procedures, an older active version can still be started or revised after a newer one is active: no text says it is superseded. A question for the owner.
- Procedures, two steps added at once or two revisions at once: the unique index refuses the second.
- Documents, two first clicks on Post at once could both reach the provider: the check and the row are apart, but no test was made and the client holds the button.
- Documents, taking a document out of a folder it is not in: rule 825 says nothing happens.
- Documents, two folder moves at once: held by the lock row and tested.
- Recruitment, a survey mail that fails does not undo the move: the comment says so on purpose.
- Recruitment, `set_particulars` clears what is left out: documented, and no screen uses it.
- Tax, a rate's per cent and formula cannot change: by design.
