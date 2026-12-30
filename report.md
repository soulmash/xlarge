# Modules 7: reading report

Modules: attendance, customer_portal, edocument, okr, payroll, purchase, service, visitors.

Read at `main` of yerly-tech/xlarge, commit `ded65fa73cc3f01a22df151e1992e71e11c2dc13` (2026-12-30). No product code was changed.

37 findings: 34 have a temporary test that states the right behaviour, was run and fails today; 3 were only read. Each entry says which, and names any part of it that was only read. A few turn on what was intended, and they say so. The temporary tests are quoted here and are not in the repository.

## In short

1. A service job's invoice is written in the company the person works in, not the job's (test run, high)
2. An order made from a request takes a foreign price as if it were in the workspace's currency (test run, high)
3. Changing the quantity of a line drops the variant's extra price (test run, high)
4. What is on its way of a product counts tonnes as kilograms (test run, high)
5. A dropship order counts as goods on their way for ever (test run, high)
6. A service job stopped in the middle of completing has no button that finishes it (test run, high)
7. Throwing the invoice draft of a service job away leaves the job impossible to invoice (test run, high)
8. A dropship order is bought by the company the person works in, not the one that sold the goods (test run, high)
9. A purchase order changed after it was e-mailed is never sent again (test run, medium)
10. An order moved to another supplier still uses up the first supplier's blanket order (test run, high)
11. After signing up on the site a customer is shown a link that cannot be followed (test run, high)
12. The history of an order, an invoice and a portal link names the wrong record (test run, high)
13. A request for quotation is sent to suppliers without a unit (test run, high)
14. The customer's quote does not say which lines are optional and offers no way to add one (test run, high)
15. Blanket orders and requests for quotation cannot be made in another currency on the screen (test run, high)
16. Two lines of an order can share one position (test run, high)
17. The search on service jobs does not find a customer (read only, medium)
18. A real Peppol invoice never becomes a draft, and nothing says so (test run, high)
19. A supplier's file in euros is entered in lira (test run, high)
20. Somebody who left inside the month is paid the whole month (test run, high)
21. Overtime is paid at nought where no hourly cost was typed, without a word (test run, high)
22. A meal card written after the first working pays no meals (test run, high)
23. A bonus typed on a payslip with overtime is swallowed (test run, high)
24. Overtime turned into leave replaces what was turned before, and is paid as well (test run, high)
25. The despatch advice writes grams, tonnes and square metres as pieces (test run, high)
26. Two suppliers with the same invoice number share one Peppol draft (test run, high)
27. The week's clock lines stop at 300, and three more attendance lists stop without a word (test run, high)
28. Annual leave granted by its type is not in the person's balance (test run, medium)
29. The clock's week counts a forgotten clock-out for days (test run, high)
30. A name with a dotted capital I is not found among leave requests (test run, high)
31. Who is absent ignores the workspace's calendar (test run, medium)
32. A work centre closed on a day still has its minutes that day (test run, high)
33. Reading the Peppol answers again writes them again (test run, high)
34. An objective's owner and title cannot be changed on its screen (read only, high)
35. An objective's period is searched in the letters it was typed in (test run, high)
36. A leave type switched off can still be asked for (test run, medium)
37. "Needs a document" on a leave type does nothing (read only, medium)

## Findings: purchase, customer_portal, service, visitors

Every test states the right behaviour and fails today.

### 1. A service job's invoice is written in the company the person works in, not the job's

- **Where:** `src/modules/service/src/jobs.rs:529`
- **What happens:** Somebody who belongs to two companies opens a job of the first one while working in the second and presses Make the invoice. The draft, and later its number, books and VAT, are the second company's. The job is marked invoiced.
- **Code:**

```
        let drafted = xlarge_module_invoice::published::draft(
            ctx,
            xlarge_module_invoice::published::DraftInvoice {
                partner: job.partner.clone(),
                note: Some(format!("{}: {}", job.code, job.description)),
```

- **Tried to refute:** `draft` passes no company, so the write takes the one worked in. Its neighbour `draft_in_company` exists for this and `src/modules/repair/src/orders.rs:869` uses it. No check in `invoice()` refuses a job of another of the person's companies: the read is allowed for every company they are in.
- **Fix size:** small. Read the job's company and call `draft_in_company`, as repair does.
- **Proof:** RUN, fails today. Test in `src/modules/service/tests/rules.rs`:

```rust
/// Temporary check: a job's invoice is of the job's company, whichever the
/// person works in.
#[tokio::test]
async fn zz_7a_a_jobs_invoice_is_its_own_companys() -> Result<()> {
    let world = ready().await?;
    let done = zz_7a_done(&world).await?;
    let grant =
        identity::sign_in(&world.handle, "owner@example.com", "a long enough password").await?;
    let home = Ctx::open(&world.db, &Store::in_memory(), "acme", &grant.token).await?;
    let user = home.principal().user.clone();
    let session = home.principal().session.clone().expect("a session");
    identity::add_company(
        &world.handle,
        Some(&session),
        &user,
        &["the".to_string()],
        Some("the"),
        "south",
        "South",
    )
    .await?;
    identity::set_current_company(&world.handle, &session, &user, "south").await?;
    let south = Ctx::open(&world.db, &Store::in_memory(), "acme", &grant.token).await?;
    let made = jobs::invoice(
        &south,
        At {
            id: done.row.id.clone(),
            version: done.row.version,
        },
    )
    .await?;
    let mut response = world
        .handle
        .conn()
        .query(
            "SELECT VALUE record::id(company ?? company:the) FROM type::record('invoice', $invoice);
             SELECT VALUE record::id(company ?? company:the) FROM type::record('service_job', $job);",
        )
        .bind(("invoice", made.invoice))
        .bind(("job", done.row.id))
        .await
        .map_err(AppError::from)?;
    let invoice: Vec<String> = response.take(0).map_err(AppError::from)?;
    let job: Vec<String> = response.take(1).map_err(AppError::from)?;
    assert_eq!(invoice, job, "the invoice is another company's");
    Ok(())
}
```

Failing line: `src/modules/service/tests/rules.rs:1360:5:`

```
assertion `left == right` failed: the invoice is another company's
  left: ["south"]
 right: ["the"]
```

- **Confidence:** high

### 2. An order made from a request takes a foreign price as if it were in the workspace's currency

- **Where:** `src/modules/purchase/src/orders/report.rs:28`, used at `src/modules/purchase/src/requests.rs:370`
- **What happens:** The new order is always in the workspace's currency. Its line takes the number of the last purchase and nothing looks at that order's currency. A product last bought at 3 US dollars is ordered at 3 lira. The line's unit is not looked at either: a price per tonne would be used per kilogram (that half was only read).
- **Code:**

```
            "SELECT unit_price, purchase_order.created_at AS at FROM purchase_order_line
             WHERE product = type::record('product', $product)
               AND purchase_order.state IN ['approved', 'partly_received', 'received']
               AND {ORDER_IN}"
```

- **Tried to refute:** A row on the supplier's price list or an open blanket replaces the figure in `add_line`, so it shows only where neither exists. The order is a draft and a person can correct it, but nothing on it says that the figure came from another currency, and approval then weighs the wrong net.
- **Fix size:** small. Take only a price in the new order's currency and unit, otherwise convert or leave nought.
- **Proof:** RUN, fails today. Test in `src/modules/purchase/tests/zz_7a.rs`:

```rust
/// A price in dollars is not a price in lira.
#[tokio::test]
async fn a_request_does_not_take_a_dollar_price_as_lira() -> Result<()> {
    let world = ready().await?;
    let today = world.buyer.today().to_string();
    xlarge_module_currency::actions::set_rate(
        &world.handle,
        serde_json::from_value(json!({ "currency": "USD", "day": today, "rate": "40" }))
            .expect("a rate"),
        "TRY",
        &today,
        &world.buyer.principal().user,
    )
    .await?;
    let bought = an_order(&world, Some("USD")).await?;
    orders::add_line(&world.buyer, a_line(&bought.row.id, "10", "KG", "3")).await?;
    let bought = orders::get(&world.handle, &bought.row.id).await?;
    orders::submit(&world.buyer, at(&bought)).await?;
    decide(&world, &world.manager, &bought.row.id).await?;

    let raised = requests::raise(
        &world.buyer,
        NewRequest {
            product: "ACID".into(),
            qty: d("5"),
            unit: None,
            note: None,
            needed_by: None,
        },
    )
    .await?;
    requests::approve(
        &world.manager,
        serde_json::from_value(json!({
            "id": raised.request.id, "version": raised.request.version
        }))
        .expect("at"),
    )
    .await?;
    let ordered = requests::order(
        &world.manager,
        Ordering {
            id: raised.request.id.clone(),
            partner: world.supplier.clone(),
        },
    )
    .await?;
    assert_eq!(ordered.row.currency, "TRY");
    assert_ne!(
        ordered.lines[0].unit_price,
        d("3"),
        "3 dollars were written as 3 lira"
    );
    Ok(())
}
```

Failing line: `src/modules/purchase/tests/zz_7a.rs:136:5:`

```
assertion `left != right` failed: 3 dollars were written as 3 lira
  left: 3
 right: 3
```

- **Confidence:** high

### 3. Changing the quantity of a line drops the variant's extra price

- **Where:** `src/modules/purchase/src/orders/lines.rs:219`
- **What happens:** A line of a variant with an extra of 15 on a price of 100 is added at 115. When only its quantity is changed, it is priced again from the supplier's list without the extra and becomes 100. The order's net falls without a word, and an approved order asks for approval at the wrong amount.
- **Code:**

```
            qty,
            &ctx.today().to_string(),
        )
        .await?
        .unwrap_or(typed)
    };
```

- **Tried to refute:** `add_line` adds the extra (`src/modules/purchase/src/orders/lines.rs:81`) and the README says "the supplier's price plus the variant's extra, in hundredths". A line that drew a blanket keeps its price, so only a listed price is affected.
- **Fix size:** small. Read the line's variant in `update_line` and add the extra as `add_line` does.
- **Proof:** RUN, fails today. Test in `src/modules/purchase/tests/zz_7a.rs`:

```rust
/// The variant's extra stays when only the quantity changes.
#[tokio::test]
async fn a_changed_quantity_keeps_the_variants_extra() -> Result<()> {
    let world = ready().await?;
    let size = product_variants::add_attribute(
        &world.handle,
        NewAttribute {
            name: "Size".into(),
            values: vec!["M".into()],
            sequence: None,
        },
    )
    .await?;
    let product = products::get(&world.handle, &acid(&world).await?).await?;
    product_variants::set_on_product(
        &world.handle,
        ProductAttributes {
            id: product.id.clone(),
            version: product.version,
            attributes: vec![size.id.clone()],
        },
    )
    .await?;
    let medium = product_variants::add_variant(
        &world.handle,
        NewVariant {
            product: product.id.clone(),
            code: Some("ACID-M".into()),
            barcode: None,
            values: vec![size.values[0].id.clone()],
            price_extra: Some(1_500),
            cost: Some(800),
        },
    )
    .await?;
    listed(&world, "100").await?;
    let order = an_order(&world, None).await?;
    let mut line = a_line(&order.row.id, "1", "KG", "1");
    line.variant = Some(medium.id);
    let added = orders::add_line(&world.buyer, line).await?;
    assert_eq!(added.line.unit_price, d("115"));
    let changed = orders::update_line(
        &world.buyer,
        LineChange {
            id: added.line.id.clone(),
            version: added.line.version,
            qty: Some(d("2")),
            unit_price: None,
            discount: None,
            expected_on: None,
        },
    )
    .await?;
    assert_eq!(changed.line.unit_price, d("115"), "the extra was dropped");
    Ok(())
}
```

Failing line: `src/modules/purchase/tests/zz_7a.rs:197:5:`

```
assertion `left == right` failed: the extra was dropped
  left: 100
 right: 115
```

- **Confidence:** high

### 4. What is on its way of a product counts tonnes as kilograms

- **Where:** `src/modules/purchase/src/published.rs:27`
- **What happens:** `on_order` adds up the quantities as typed. Two tonnes on order of a product kept in kilograms count as 2, not 2000. Purchase planning then suggests buying again what is already ordered; with a small pack unit it is the other way round and too little is suggested. Requests are summed the same way.
- **Code:**

```
             LET $lines = (SELECT id, qty FROM purchase_order_line
                 WHERE product = $product
                   AND purchase_order.state IN ['draft', 'waiting', 'approved', 'partly_received']
                   AND {ORDER_IN});
             LET $ordered = <decimal> math::sum($lines.qty);
```

- **Tried to refute:** `src/modules/manufacturing/src/planning.rs:203` adds the answer to the stock on hand, which is in the product's unit, with no conversion. Receipts are kept against the line in the same unit, so the subtraction is consistent and hides nothing.
- **Fix size:** medium. Convert each line and request to the product's unit before the sum.
- **Proof:** RUN, fails today. Test in `src/modules/purchase/tests/zz_7a.rs`:

```rust
/// Two tonnes on their way are two thousand kilograms of a product kept in
/// kilograms.
#[tokio::test]
async fn what_is_on_its_way_is_in_the_products_unit() -> Result<()> {
    let world = ready().await?;
    let order = an_order(&world, None).await?;
    orders::add_line(&world.buyer, a_line(&order.row.id, "2", "TON", "1000")).await?;
    let coming = published::on_order(&world.handle, &acid(&world).await?).await?;
    assert_eq!(coming, d("2000"), "two tonnes counted as two kilograms");
    Ok(())
}
```

Failing line: `src/modules/purchase/tests/zz_7a.rs:209:5:`

```
assertion `left == right` failed: two tonnes counted as two kilograms
  left: 2
 right: 2000
```

- **Confidence:** high

### 5. A dropship order counts as goods on their way for ever

- **Where:** `src/modules/purchase/src/published.rs:28`
- **What happens:** A dropship order goes from the supplier to the customer and is never received here. `on_order` still counts it, and since nothing is ever received for it, it never stops counting. Planning believes the goods are coming and does not suggest buying them.
- **Code:**

```
                 WHERE product = $product
                   AND purchase_order.state IN ['draft', 'waiting', 'approved', 'partly_received']
```

- **Tried to refute:** No other condition in the query names `dropship`, the order cannot be received (`receivable` is false), and nothing moves it to `received`. An order for a service has the same shape but its product is not planned, so it does no harm.
- **Fix size:** small. Leave dropship orders out of the query.
- **Proof:** RUN, fails today. Test in `src/modules/purchase/tests/zz_7a.rs`:

```rust
/// Goods the supplier sends straight to the customer never come here.
#[tokio::test]
async fn a_dropship_is_not_on_its_way_here() -> Result<()> {
    let world = ready().await?;
    listed(&world, "100").await?;
    published::raise_dropship(&world.buyer, "ACID", d("2"), "sale-1")
        .await?
        .expect("one supplier");
    let coming = published::on_order(&world.handle, &acid(&world).await?).await?;
    assert_eq!(coming, Decimal::ZERO, "a dropship was counted as coming in");
    Ok(())
}
```

Failing line: `src/modules/purchase/tests/zz_7a.rs:222:5:`

```
assertion `left == right` failed: a dropship was counted as coming in
  left: 2
 right: 0
```

- **Confidence:** high

### 6. A service job stopped in the middle of completing has no button that finishes it

- **Where:** `src/modules/service/src/jobs.rs:174`
- **What happens:** Completing issues the parts one by one while the job is in `completing`. If the call is cut off there, or a part cannot be put back, `complete` can go on from where it stopped, but the job's screen no longer shows Complete, nor Cancel. The job stays there for good and its parts have left the shelf.
- **Code:**

```
    let can_work = open && may_work(ctx, &row).is_ok();
    Ok(Job {
        open,
        can_work,
        can_start: can_work && row.state == "planned",
        can_complete: can_work && row.state == "in_progress",
```

- **Tried to refute:** The README says "A stopped call resumes" and "a failed put-back can be retried before the job returns to in progress", and `src/jobs/completion.rs` holds that code. The form in `surfaces/job.toml` is shown only when `/job/canComplete`. No scheduled job picks such a job up. Existing tests resume by calling the function, not from what the screen offers.
- **Fix size:** small. Let `can_complete` be true in `completing` for whoever may work on the job, with a line that says it was interrupted.
- **Proof:** RUN, fails today. Test in `src/modules/service/tests/rules.rs`:

```rust
/// Temporary check: a job stopped while completing still offers Complete,
/// which is what finishes it.
#[tokio::test]
async fn zz_7a_a_job_left_completing_can_be_completed_on_its_screen() -> Result<()> {
    let world = ready().await?;
    let job = started(&world).await?;
    leave_completing(
        &world.handle,
        &job.id,
        "parts_out = 0, complete_version = version",
    )
    .await?;
    let shown = jobs::job(&world.tech, &job.id).await?;
    assert_eq!(shown.row.state, "completing");
    assert!(shown.can_complete, "no way on from completing");
    Ok(())
}
```

Failing line: `src/modules/service/tests/rules.rs:1378:5:`

```
no way on from completing
```

- **Confidence:** high

### 7. Throwing the invoice draft of a service job away leaves the job impossible to invoice

- **Where:** `src/modules/service/src/hooks.rs:29` (no hook), `src/modules/service/src/jobs.rs:498`
- **What happens:** The draft made from a job can be thrown away on the invoice's screen. The job keeps the id of the invoice that is gone, shows no Make the invoice, and answers that it was invoiced. The work is never billed unless somebody types the invoice by hand.
- **Code:**

```
pub fn definitions() -> Vec<HookDef> {
    vec![]
}
```

- **Tried to refute:** `invoice.delete_draft` clears an order's link itself and nothing of a service job's. The invoice help says of a thrown-away draft that "its order can then be invoiced again", and `src/modules/project/src/hooks.rs:28` frees billed hours on the same action. The schema's `service_job_done_is_final` refuses any change of a set invoice, so an administrator cannot repair it either.
- **Fix size:** medium. A hook on `invoice.delete_draft` that clears the job's invoice, and a schema rule that lets it be cleared once that invoice no longer exists.
- **Proof:** RUN, fails today. Test in `src/modules/service/tests/rules.rs`:

```rust
/// Temporary check: a draft thrown away leaves the job to be invoiced again.
#[tokio::test]
async fn zz_7a_a_deleted_draft_lets_the_job_be_invoiced_again() -> Result<()> {
    let world = ready().await?;
    let done = zz_7a_done(&world).await?;
    let mut registry = xlarge_platform::registry::Registry::new();
    registry.add(xlarge_platform::actions::definitions())?;
    registry.add(xlarge_module_invoice::actions::definitions())?;
    registry.add(xlarge_module_service::actions::definitions())?;
    registry.add_hooks(xlarge_module_service::hooks::definitions())?;
    let id = jobs::invoice(
        &world.owner,
        At {
            id: done.row.id.clone(),
            version: done.row.version,
        },
    )
    .await?
    .invoice;
    let draft = xlarge_module_invoice::invoices::get(&world.handle, &id).await?;
    registry
        .call(
            &world.owner,
            "invoice.delete_draft",
            json!({ "id": id, "version": draft.row.version }),
        )
        .await?;
    let now = jobs::job_row(&world.handle, &done.row.id).await?;
    let again = jobs::invoice(
        &world.owner,
        At {
            id: now.id.clone(),
            version: now.version,
        },
    )
    .await;
    assert!(
        again.is_ok(),
        "the draft is gone and the job cannot be invoiced: {:?}",
        again.err().map(|err| err.code)
    );
    Ok(())
}
```

Failing line: `src/modules/service/tests/rules.rs:1418:5:`

```
the draft is gone and the job cannot be invoiced: Some("service.invoiced")
```

- **Confidence:** high

### 8. A dropship order is bought by the company the person works in, not the one that sold the goods

- **Where:** `src/modules/purchase/src/published.rs:148`; caller `src/apps/server/src/fulfil_port.rs:90`
- **What happens:** A person in two companies confirms a sale of the first while working in the second. An ordinary purchase request goes to the selling company; a dropship order goes to the second, which then owes the supplier for goods it did not sell.
- **Code:**

```
            note: None,
            dropship: true,
            service: false,
            origin: Some(origin.to_string()),
            company: None,
        },
```

- **Tried to refute:** In the same file of the server, `purchase()` looks the sale's company up with the comment "The goods are asked for by the company that sold them."; `dropship()` does not. `write_order` with no company takes the one worked in. The test calls the function with a real sale's id as its origin; the way through the sale's confirmation was only read.
- **Fix size:** small. Look the company up in `dropship()` and pass it on.
- **Proof:** RUN, fails today. Test in `src/modules/purchase/tests/zz_7a.rs`:

```rust
/// A dropship order belongs to the company that sold the goods.
#[tokio::test]
async fn a_dropship_is_bought_by_the_company_that_sold_it() -> Result<()> {
    let world = ready().await?;
    listed(&world, "100").await?;
    let customer = supplier(&world, "A buyer").await?;
    let sale = xlarge_module_sales::orders::create(
        &world.buyer,
        xlarge_module_sales::orders::NewOrder {
            partner: customer,
            currency: None,
            note: None,
        },
    )
    .await?;
    world
        .handle
        .conn()
        .query(
            "CREATE type::record('company', 'south') SET
                 name = 'South', tax_number = '1234567890'",
        )
        .await?
        .check()?;
    let grant =
        identity::sign_in(&world.handle, "buyer@example.com", "a long enough password").await?;
    let opened = Ctx::open(&world.db, &Store::in_memory(), "acme", &grant.token).await?;
    let user = opened.principal().user.clone();
    for mine in ["the", "south"] {
        identity::add_company_member(&world.handle, mine, &user).await?;
    }
    let session = opened.principal().session.clone().expect("a session");
    identity::set_current_company(&world.handle, &session, &user, "south").await?;
    let south = Ctx::open(&world.db, &Store::in_memory(), "acme", &grant.token).await?;
    let sold_by = xlarge_platform::company::reads_record(
        south.handle(),
        "sales_order",
        &sale.row.id,
    )
    .await?
    .flatten();
    assert_eq!(sold_by.as_deref(), Some("the"));
    let code = published::raise_dropship(&south, "ACID", d("2"), &sale.row.id)
        .await?
        .expect("one supplier");
    let mut response = world
        .handle
        .conn()
        .query("SELECT VALUE record::id(company) FROM purchase_order WHERE code = $code")
        .bind(("code", code))
        .await?;
    let company: Vec<String> = response.take(0).map_err(AppError::from)?;
    assert_eq!(company, vec!["the".to_string()], "bought by another company");
    Ok(())
}
```

Failing line: `src/modules/purchase/tests/zz_7a.rs:278:5:`

```
assertion `left == right` failed: bought by another company
  left: ["south"]
 right: ["the"]
```

- **Confidence:** high

### 9. A purchase order changed after it was e-mailed is never sent again

- **Where:** `src/modules/purchase/src/mailing.rs:172`
- **What happens:** An approved order is e-mailed, then its quantity is changed and it is approved again. E-mail it is offered and answers as sent, but it returns the mark of the first message: nothing goes out. The supplier delivers the old quantity.
- **Code:**

```
    if let Some(kept) = marked(handle, kind, document, address).await? {
        return Ok(kept);
    }
```

- **Tried to refute:** The README's rule is "The same document to the same address is queued once", and the existing test sends an order that did not change. An order approved anew at another quantity is another document. The unique index `purchase_sent_once` holds kind, document and address only, so there is no way round it on the screen.
- **Fix size:** medium. Put the approval or the order's version into the mark, its index and the outbox's key.
- **Proof:** RUN, fails today. Test in `src/modules/purchase/tests/mailing.rs`:

```rust
/// Temporary check: an order changed and approved again is another document,
/// and its supplier is sent it.
#[tokio::test]
async fn zz_7a_a_changed_order_is_mailed_again() -> Result<()> {
    let world = ready().await?;
    let draft = order_for(&world, &world.supplier).await?;
    let sent = orders::submit(
        &world.buyer,
        At {
            id: draft.row.id.clone(),
            version: draft.row.version,
        },
    )
    .await?;
    approve(&world, &sent.row.id).await?;
    mailing::send_order(&world.buyer, &sent.row.id).await?;
    assert_eq!(waiting(&world).await?, 1);
    let line = orders::get(&world.handle, &sent.row.id).await?.lines[0].clone();
    orders::update_line(
        &world.buyer,
        serde_json::from_value(serde_json::json!({
            "id": line.id, "version": line.version, "qty": "99"
        }))
        .expect("a change"),
    )
    .await?;
    approve(&world, &sent.row.id).await?;
    let now = orders::get(&world.handle, &sent.row.id).await?;
    assert_eq!((now.sendable, now.lines[0].qty), (true, d("99")));
    mailing::send_order(&world.buyer, &sent.row.id).await?;
    assert_eq!(
        waiting(&world).await?,
        2,
        "the supplier was never sent the changed order"
    );
    Ok(())
}
```

Failing line: `src/modules/purchase/tests/mailing.rs:380:5:`

```
assertion `left == right` failed: the supplier was never sent the changed order
  left: 1
 right: 2
```

- **Confidence:** medium

### 10. An order moved to another supplier still uses up the first supplier's blanket order

- **Where:** `src/modules/purchase/src/orders/changes.rs:303`
- **What happens:** A line that drew 10 from supplier A's blanket order keeps that draw, and A's price, when the order is changed to supplier B. A's agreement shows 10 less left to order, and B is sent an order at A's price. The same holds when the currency is changed (only read).
- **Code:**

```
            "LET $changed = (UPDATE type::record('purchase_order', $id) SET
                 partner = IF ($partner ?? NONE) = NONE THEN partner
                           ELSE type::record('partner', $partner) END,
                 currency = $currency ?? currency,
```

- **Tried to refute:** The draw is given back in two places only, taking the line off and cancelling (`src/blankets.rs`, `RELEASE_LINE` and `RELEASE_ORDER`); `update` calls neither. The README says that another supplier's blanket is not used.
- **Fix size:** medium. Give the draws back and price the lines again when the supplier or the currency changes, or refuse the change while a line holds a draw.
- **Proof:** RUN, fails today. Test in `src/modules/purchase/tests/zz_7a.rs`:

```rust
/// An order moved to another supplier gives the first one's agreement back.
#[tokio::test]
async fn another_supplier_gives_the_agreement_back() -> Result<()> {
    let world = ready().await?;
    let agreed = blankets::add(
        &world.buyer,
        NewBlanket {
            partner: world.supplier.clone(),
            from_on: "2020-01-01".into(),
            to_on: "2099-12-31".into(),
            currency: None,
        },
    )
    .await?;
    blankets::add_line(
        &world.buyer,
        NewBlanketLine {
            id: agreed.id.clone(),
            product: "ACID".into(),
            qty: d("100"),
            unit_price: d("7"),
        },
    )
    .await?;
    let agreed = blankets::get(&world.handle, &agreed.id).await?;
    blankets::open(
        &world.buyer,
        serde_json::from_value(json!({ "id": agreed.id, "version": agreed.version })).expect("at"),
    )
    .await?;
    let order = an_order(&world, None).await?;
    let line = orders::add_line(&world.buyer, a_line(&order.row.id, "10", "KG", "20")).await?;
    assert_eq!(line.line.unit_price, d("7"));
    let other = supplier(&world, "Glassware Ltd").await?;
    let now = orders::get(&world.handle, &order.row.id).await?;
    orders::update(
        &world.buyer,
        OrderChange {
            id: now.row.id.clone(),
            version: now.row.version,
            partner: Some(other),
            currency: None,
            note: None,
            supplier_despatch: None,
        },
    )
    .await?;
    let agreed = blankets::get(&world.handle, &agreed.id).await?;
    assert_eq!(
        agreed.lines[0].taken,
        Decimal::ZERO,
        "another supplier's order still draws the agreement"
    );
    Ok(())
}
```

Failing line: `src/modules/purchase/tests/zz_7a.rs:330:5:`

```
assertion `left == right` failed: another supplier's order still draws the agreement
  left: 10
 right: 0
```

- **Confidence:** high

### 11. After signing up on the site a customer is shown a link that cannot be followed

- **Where:** `src/modules/customer_portal/src/account.rs:251`; caller `src/apps/server/src/site/account.rs:141`
- **What happens:** The page "Your link, shown once" prints `/#portal=...` as plain text. There is no site name in it and nothing to press. A customer who copies it has no working address, and it is not shown again.
- **Code:**

```
        "<!DOCTYPE html><html lang=\"{language}\"><head><meta charset=\"utf-8\"><title>{title}</title></head><body><h1>{title}</h1><p>{link}</p></body></html>"
```

- **Tried to refute:** The link is stored without a host (`src/actions.rs:114`). The staff form adds the host before showing it (`src/apps/web/src/components/form.tsx`), this page does not, and it has no script. The caller passes the stored text as it is.
- **Fix size:** small. Write it as an `href` with the site's own address as the text.
- **Proof:** RUN, fails today. Test in `src/modules/customer_portal/tests/rules.rs`:

```rust
/// Temporary check: the page after a sign-up gives an address that opens.
#[test]
fn zz_7a_a_sign_up_ends_with_a_link_to_follow() {
    let page = xlarge_module_customer_portal::account::sign_up_done("en", "/#portal=abc");
    assert!(
        page.contains("href=") || page.contains("https://"),
        "nothing to press and no address: {page}"
    );
}
```

Failing line: `src/modules/customer_portal/tests/rules.rs:1041:5:`

```
nothing to press and no address: <!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><title>Your link, shown once</title></head><body><h1>Your link, shown once</h1><p>/#portal=abc</p></body></html>
```

- **Confidence:** high

### 12. The history of an order, an invoice and a portal link names the wrong record

- **Where:** `src/modules/purchase/src/actions/subjects.rs:111` (also lines 31, 36, 46, 116, 126); `src/modules/customer_portal/src/actions.rs:401`
- **What happens:** The id is looked for in the answer first. Entering a supplier's invoice answers with the invoice, so the entry says "purchase order" with the invoice's id; a payment is filed as an invoice with the payment's id. These entries are missing from the history of the order or invoice, and a rule that watches the order is given an id that is no order. For a portal link the first issue names no record at all, and a reissue names the link it replaced.
- **Code:**

```
    SubjectDef {
        action: "purchase.enter_invoice",
        kind: "purchase_order",
        id: "id",
    },
```

- **Tried to refute:** `src/platform/src/registry/defs.rs` says the id is "looked for in what the action answered, then in the before-image it remembered, then in what it was given", and `src/platform/src/registry/audit.rs` does so. `purchase.receive` and `purchase.add_line` name the field `order` for this reason. Sending an order or request, a debit note and a blanket line were only read.
- **Fix size:** small to medium. Answer the parent's id under a name of its own and use that name; for the portal use `link`.
- **Proof:** RUN, fails today. The portal half failed too, in `src/modules/customer_portal/tests/rules.rs`, `zz_7a_the_chain_names_the_link_that_was_issued`: `assertion `left == right` failed: first issue, then its replacement left: [None, Some("01MB4E2C67J8QEY07ZYSBA7XTF")] right: [Some("01MB4E2C67J8QEY07ZYSBA7XTF"), Some("01MB4E2D3A7SNE3XBS43TA4GRR")]`. Test in `src/modules/purchase/tests/zz_7a.rs`:

```rust
/// The chain's entry about an order names the order.
#[tokio::test]
async fn an_entered_invoice_is_found_from_its_order() -> Result<()> {
    let world = ready().await?;
    let mut registry = Registry::new();
    registry.add(xlarge_platform::actions::definitions())?;
    registry.add(xlarge_module_purchase::actions::definitions())?;
    registry.about(xlarge_module_purchase::actions::SUBJECTS)?;
    listed(&world, "100").await?;
    let code = published::raise_dropship(&world.buyer, "ACID", d("2"), "sale-1")
        .await?
        .expect("one supplier");
    let mut response = world
        .handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM purchase_order WHERE code = $code")
        .bind(("code", code))
        .await?;
    let ids: Vec<String> = response.take(0).map_err(AppError::from)?;
    let order = ids[0].clone();
    let bill = registry
        .call(
            &world.buyer,
            "purchase.enter_invoice",
            json!({ "id": order, "number": "SUP-1", "day": world.buyer.today().to_string(),
                    "net": "200", "vat": "40" }),
        )
        .await?;
    let invoice = bill["id"].as_str().expect("an invoice").to_string();
    registry
        .call(
            &world.buyer,
            "purchase.record_payment",
            json!({ "id": invoice, "paidOn": world.buyer.today().to_string(),
                    "amount": "1", "method": "cash" }),
        )
        .await?;
    let mut response = world
        .handle
        .conn()
        .query("SELECT VALUE subject_id FROM audit WHERE action = 'purchase.enter_invoice'")
        .query("SELECT VALUE subject_id FROM audit WHERE action = 'purchase.record_payment'")
        .await?;
    let entered: Vec<Option<String>> = response.take(0).map_err(AppError::from)?;
    let paid: Vec<Option<String>> = response.take(1).map_err(AppError::from)?;
    assert_eq!(
        (entered, paid),
        (vec![Some(order)], vec![Some(invoice)]),
        "the chain names another record under purchase_order and purchase_invoice"
    );
    Ok(())
}
```

Failing line: `src/modules/purchase/tests/zz_7a.rs:460:5:`

```
assertion `left == right` failed: the chain names another record under purchase_order and purchase_invoice
  left: ([Some("01MB4FHAM7DCHYWKZC642HTN02")], [Some("01MB4FHD14G11146M6BA6WGJS1")])
 right: ([Some("01MB4FH65GYZJD1AHTZXJJBMT2")], [Some("01MB4FHAM7DCHYWKZC642HTN02")])
```

- **Confidence:** high

### 13. A request for quotation is sent to suppliers without a unit

- **Where:** `src/modules/purchase/src/rfqs.rs:319`
- **What happens:** The form that starts a request has no unit, and the write stores none. The first product then has a quantity and no unit on the screen and in the PDF for the suppliers: "2" of a product may be read as kilograms or drums, and the offers cannot be compared.
- **Code:**

```
        .bind("unit", tidy(input.unit))
```

- **Tried to refute:** Further lines of the same request take the product's unit when none is given (`src/modules/purchase/src/rfqs.rs:432`), and so do the lines of an order. `surfaces/rfqs.toml` has no unit field, so every request made on the screen is affected.
- **Fix size:** small. Take the product's unit as the further lines do.
- **Proof:** RUN, fails today. Test in `src/modules/purchase/tests/zz_7a.rs`:

```rust
/// A request for quotation is asked in the product's unit when none is named.
#[tokio::test]
async fn a_request_for_quotation_names_the_products_unit() -> Result<()> {
    let world = ready().await?;
    let asked = rfqs::add(
        &world.buyer,
        NewRfq {
            product: "ACID".into(),
            qty: d("2"),
            unit: None,
            currency: None,
            needed_by: None,
            note: None,
        },
    )
    .await?;
    assert_eq!(asked.row.unit.as_deref(), Some("KG"), "asked with no unit");
    Ok(())
}
```

Failing line: `src/modules/purchase/tests/zz_7a.rs:354:5:`

```
assertion `left == right` failed: asked with no unit
  left: None
 right: Some("KG")
```

- **Confidence:** high

### 14. The customer's quote does not say which lines are optional and offers no way to add one

- **Where:** `src/modules/customer_portal/surfaces/quote.toml:84`
- **What happens:** An optional line is listed like any other while the total leaves it out, so the lines do not add up to the total and nothing says why. The customer can only accept or reject.
- **Code:**

```
    /// Optional lines this customer adds before accepting. A rejection
    /// ignores them. Left out, nothing is added.
    #[serde(default)]
    pub add: Vec<String>,
```

- **Tried to refute:** The write takes the lines to add (code above), and `src/modules/sales/help/quote.en.md:22` says an optional line stays out of the total "until you or the customer add it". The screen has neither the field nor a column for `optional` or `included`.
- **Fix size:** medium. A mark in the table and a choice of optional lines on the form.
- **Proof:** RUN, fails today. Test in `src/modules/customer_portal/tests/quotes.rs`:

```rust
/// Temporary check: a customer can choose an optional line, as the help says,
/// or at least see which lines are optional.
#[test]
fn zz_7a_the_quote_says_which_lines_are_optional() {
    let screen = xlarge_catalog::SurfaceDef::parse(include_str!("../surfaces/quote.toml"))
        .expect("a screen");
    let chosen = screen.components.iter().any(|one| {
        one.parent.as_deref() == Some("decide")
            && one.properties.get("field").and_then(|it| it.as_str()) == Some("add")
    });
    let lines = screen
        .components
        .iter()
        .find(|one| one.id == "lines")
        .expect("the lines");
    let told = format!("{:?}", lines.properties);
    assert!(
        chosen || told.contains("optional") || told.contains("included"),
        "no choice and no mark of an optional line"
    );
}
```

Failing line: `src/modules/customer_portal/tests/quotes.rs:805:5:`

```
no choice and no mark of an optional line
```

- **Confidence:** high

### 15. Blanket orders and requests for quotation cannot be made in another currency on the screen

- **Where:** `src/modules/purchase/surfaces/rfqs.toml:26`, `src/modules/purchase/surfaces/blankets.toml:24`
- **What happens:** Both writes take a currency and both forms leave it out, so each is made in the workspace's currency. An agreement in euros cannot be entered, and an order in euros never draws one, since the currencies must be equal.
- **Code:**

```
    #[serde(default)]
    pub currency: Option<String>,
}
```

- **Tried to refute:** The forms for orders and for supplier prices have the field. No other screen changes the currency of a blanket or a request afterwards.
- **Fix size:** small. The same currency field as on the order's form.
- **Proof:** RUN, fails today. Test in `src/modules/purchase/tests/zz_7a.rs`:

```rust
/// The forms offer the currency their writes take.
#[test]
fn the_forms_for_agreements_and_quotations_ask_the_currency() {
    let mut without = Vec::new();
    for (name, text, form) in [
        (
            "rfqs",
            include_str!("../surfaces/rfqs.toml"),
            "purchase.add_rfq",
        ),
        (
            "blankets",
            include_str!("../surfaces/blankets.toml"),
            "purchase.add_blanket",
        ),
    ] {
        let screen = xlarge_catalog::SurfaceDef::parse(text).expect("a screen");
        let form = screen
            .components
            .iter()
            .find(|one| one.properties.get("submit").and_then(|it| it.as_str()) == Some(form))
            .expect("the form");
        if !screen.components.iter().any(|one| {
            one.parent.as_deref() == Some(form.id.as_str())
                && one.properties.get("field").and_then(|it| it.as_str()) == Some("currency")
        }) {
            without.push(name);
        }
    }
    assert!(without.is_empty(), "no currency on: {without:?}");
}
```

Failing line: `src/modules/purchase/tests/zz_7a.rs:387:5:`

```
no currency on: ["rfqs", "blankets"]
```

- **Confidence:** high

### 16. Two lines of an order can share one position

- **Where:** `src/modules/purchase/src/orders/lines.rs:93`
- **What happens:** The next position is the number of lines plus one. With lines 1, 2 and 3, taking off 2 and adding one gives two lines at 3, and their order on the screen and the PDF is then not fixed.
- **Code:**

```
             LET $next = array::len(SELECT VALUE id FROM purchase_order_line
                                    WHERE purchase_order = $order) + 1;
```

- **Tried to refute:** `RELEASE_LINE` does not number the rest again, and the index on order and position is not unique. No screen of this module offers taking one line off, so it takes another caller of `purchase.remove_line`.
- **Fix size:** small. Use the highest position plus one.
- **Proof:** RUN, fails today. Test in `src/modules/purchase/tests/zz_7a.rs`:

```rust
/// Each line of an order has its own place.
#[tokio::test]
async fn a_line_added_after_one_was_removed_has_its_own_place() -> Result<()> {
    let world = ready().await?;
    let order = an_order(&world, None).await?;
    let mut ids = Vec::new();
    for price in ["1", "2", "3"] {
        let added = orders::add_line(&world.buyer, a_line(&order.row.id, "1", "KG", price)).await?;
        ids.push(added.line.id);
    }
    orders::remove_line(&world.buyer, &ids[1]).await?;
    orders::add_line(&world.buyer, a_line(&order.row.id, "1", "KG", "4")).await?;
    let mut places: Vec<_> = orders::get(&world.handle, &order.row.id)
        .await?
        .lines
        .iter()
        .map(|line| line.position)
        .collect();
    places.sort_unstable();
    let all = places.clone();
    places.dedup();
    assert_eq!(places, all, "two lines at one place");
    Ok(())
}
```

Failing line: `src/modules/purchase/tests/zz_7a.rs:411:5:`

```
assertion `left == right` failed: two lines at one place
  left: [1, 3]
 right: [1, 3, 3]
```

- **Confidence:** high that it happens, low that people meet it

### 17. The search on service jobs does not find a customer

- **Where:** `src/modules/service/src/jobs.rs:216`
- **What happens:** The list of jobs shows the customer's name, and typing that name into its search finds nothing unless it also stands in the description.
- **Code:**

```
        conditions.push(
            "(fn::fold_key(code) CONTAINS fn::fold_key($query) \
             OR fn::fold_key(description) CONTAINS fn::fold_key($query))",
        );
```

- **Tried to refute:** The box is there (`surfaces/jobs.toml:75`). The box is not broken, it answers for the code and the description; this is a gap rather than a wrong answer. It resembles the search boxes corrected in the newest commit of the branch.
- **Fix size:** small. Add the partner's name to the condition.
- **Proof:** read only, no test was run: whether the customer belongs in the search is a choice, not a stated rule.
- **Confidence:** medium

## Findings: attendance, edocument, okr, payroll

### 18. A real Peppol invoice never becomes a draft, and nothing says so

- **Where:** `src/modules/edocument/src/peppol.rs:552`, `src/modules/edocument/src/network.rs:337`
- **What happens:** BIS Billing 3.0 writes a `currencyID` on every amount and a `unitCode` on every quantity. The reader finds only tags with no attribute, so `TaxExclusiveAmount` is missing for it and the file is refused inside the receive, where any error becomes "no draft". **Receive from Peppol** lists the document as **Received**; there is no supplier draft and nothing says the file was not read. The file this product itself writes cannot be read either. With the header repaired, each line would still fall back to quantity 1 and amount 0.
- **Code:**

```rust
fn tag(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
```

```rust
let draft = match received_draft(handle, &one, &company).await {
    Ok(id) => Some(id),
    Err(err) if err.code == "db.duplicate" => kept_draft(handle, &one, &company).await?,
```

- **Tried to refute:** The UBL-TR reader beside it (`check.rs`, `tagged`) does read attributes. A comment says an unreadable file is kept "so nothing disappears silently", but `draft` is on no column of `peppol.toml`. The existing tests use a hand-made file with no attributes; `review_places.rs` takes `currencyID="TRY"` out before it expects a draft, and its test with the product's own file checks the company only.
- **Fix size:** medium: read tags with attributes in `peppol::draft`, and keep on the row why a file was not read.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn a_peppol_invoice_with_its_currency_becomes_a_draft() -> Result<()> {
    wired();
    let handle = ready().await?;
    let receiver = put("found-real", "F-1", bis("Acme GmbH", "DE123456789", "RE-1"));
    let rows = network::receive_from(&handle, &receiver).await?;
    assert_eq!(rows.len(), 1);
    assert!(rows[0].draft.is_some(), "state {}, no draft", rows[0].state);
    Ok(())
}
```

Failing line:

```
state received, no draft
```
- **Confidence:** high

### 19. A supplier's file in euros is entered in lira

- **Where:** `src/modules/edocument/src/actions.rs:207`
- **What happens:** A draft keeps the file's currency. Confirming it onto an order hands purchase the two amounts without it, and purchase enters them in the order's. A file of 1,000.00 EUR confirmed onto a TRY order becomes a supplier invoice of 1,000.00 TRY, with no refusal.
- **Code:**

```rust
let entered = xlarge_module_purchase::published::enter_supplier_invoice(
    ctx,
    &order,
    &draft.number,
    &draft.day,
    Decimal::new(draft.net_kurus, draft.places),
```

- **Tried to refute:** `enter_supplier_invoice` says its amounts are "in the order's currency" and takes no currency, so only this caller can compare. The existing currency test gives the order and the file the same one. Confirming is on no screen yet; it is an action.
- **Fix size:** small: compare the two currencies before entering, and refuse.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn found_7b_a_file_in_another_currency_is_not_entered_in_the_order_s() -> Result<()> {
    let world = ready().await?;
    let order = an_order(&world).await?;
    let day = world.buyer.today();
    let xml = file("EDO2026000000001", "uuid-euro", &day.to_string()).replace("TRY", "EUR");
    let draft = actions::receive(&world.handle, &xml, day.date).await?;
    assert_eq!((draft.currency.as_str(), draft.net_kurus), ("EUR", 100_000));
    let confirmed =
        actions::confirm(&world.buyer, &draft.id, draft.version, Some(&order.row.id)).await;
    let mut kept = world
        .handle
        .conn()
        .query("SELECT VALUE string::concat(<string> net, ' ', currency) FROM purchase_invoice")
        .await
        .map_err(AppError::from)?;
    let entered: Vec<String> = kept.take(0).map_err(AppError::from)?;
    assert!(confirmed.is_err(), "1000.00 EUR was entered as {entered:?}");
    Ok(())
}
```

Failing line:

```
1000.00 EUR was entered as ["1000 TRY"]
```
- **Confidence:** high

### 20. Somebody who left inside the month is paid the whole month

- **Where:** `src/modules/payroll/src/runs.rs:374`
- **What happens:** The help tells the person to enter the last day of a leaver's final contract before working payroll out. That moves the last week's overtime and nothing else: with a last contract that ends on 10 October, October is 30 days and the full gross. A draft line lets only the extra and the meal days change, so the days cannot be put right by hand. Archiving the staff card takes the person off the run altogether.
- **Code:**

```rust
// A whole month is thirty days; one begun inside it, its own.
let mut left = if start == first {
    30
} else {
    ((last - start).num_days() + 1).min(30)
};
```

- **Tried to refute:** `month_spans` knows only the days cards begin. The contracts are read in the same function for the wage and the last week, never for the days. The README describes a hire inside a month and no leaver. A comment in `tests/exemption.rs` speaks of a leaver "whose ten days a run does not know", so the gap is known, but nothing in the product says it.
- **Fix size:** medium: end the spans at the last contract's last day; or at least let the days be changed and name on the run whose contract ended.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn a_person_who_left_inside_the_month_is_paid_their_days() -> Result<()> {
    let (_db, _handle, owner) = setup("UTC", "2026-11-02T09:00:00Z").await?;
    let (_, card) = employee_since(&owner, "2020-01-01", "2026-01-01").await?;
    contracts::add_contract(
        &owner,
        NewContract {
            employee: card.clone(),
            starts_on: "2026-01-01".into(),
            ends_on: Some("2026-10-10".into()),
            kind: "fixed".into(),
            wage_kurus: 3_000_000,
            calendar: None,
        },
    )
    .await?;
    let line = payslip(&owner, &card, "2026-10").await?;
    assert_eq!((line.days, line.gross), (10, d("10000.00")));
    Ok(())
}
```

Failing line:

```
left: (30, 30000)
right: (10, 10000.00)
```
- **Confidence:** high on what happens, medium on whether it is left for later on purpose

### 21. Overtime is paid at nought where no hourly cost was typed, without a word

- **Where:** `src/modules/payroll/src/runs.rs:638`
- **What happens:** The payslip shows three overtime hours and 0.00 beside them, the run can be reviewed and closed, and nothing names the person. The hourly cost is a row of its own that nothing derives from the wage, and no screen sets it (`employees.set_hour_cost` is on no surface), so a workspace that works by its screens pays no overtime at all.
- **Code:**

```rust
let overtime_hours = hours.map_or(Decimal::ZERO, |h| h.hours);
let overtime_pay =
    hours
        .zip(rates.get(&card.employee))
        .map_or(Decimal::ZERO, |(h, kurus)| {
```

- **Tried to refute:** `hour_costs_on` leaves out a card with no rate. The README says the pay is at the hourly cost, not what happens without one; the help does not mention an hourly cost. The run already warns of other things (`weeksToCheck`, `short`), not of this.
- **Fix size:** small to name the people on the run or refuse the review; medium with a screen for the hourly cost.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn overtime_with_no_hourly_cost_is_not_paid_at_nought_silently() -> Result<()> {
    let (_db, handle, owner) = setup("UTC", "2026-10-14T09:00:00Z").await?;
    // Linked and paid by a card like the others, with no hourly cost.
    let person = identity::create_user(
        &handle,
        NewUser {
            email: "eva@acme.test".into(),
            name: "Eva".into(),
            role: Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?
    .id;
    let made = xlarge_module_employees::actions::create(
        &handle,
        "system",
        serde_json::from_value(serde_json::json!({ "name": "Eva", "hiredAt": "2020-01-01" }))
            .expect("a card"),
    )
    .await?;
    xlarge_module_employees::actions::link_user(
        &handle,
        xlarge_module_employees::model::Linking {
            id: made.id.clone(),
            version: made.version,
            user: Some(Some(person.clone())),
        },
    )
    .await?;
    the_year(&owner, "2026").await?;
    crate::rules::a_card(&owner, &made.id, "2026-01-01", "30000").await?;
    let card = made.id;
    for day in WEEK {
        shift(
            &handle,
            &person,
            (day, &format!("{day}T08:00:00Z")),
            (day, &format!("{day}T16:00:00Z")),
        )
        .await?;
    }
    let run = runs::create(&owner, NewRun { month: "2026-10".into() }).await?;
    let worked = runs::work_out(&owner, At { id: run.row.id, version: run.row.version }).await;
    let paid = worked.map(|run| {
        let line = run.lines.into_iter().find(|line| line.employee == card).expect("a line");
        (line.overtime_hours, line.overtime_pay)
    });
    // Refused, or paid at something: three hours at nought is neither.
    assert!(
        !matches!(paid, Ok((hours, pay)) if hours == d("3") && pay == d("0")),
        "worked out without a word: {paid:?}"
    );
    Ok(())
}
```

Failing line:

```
worked out without a word: Ok((3, 0))
```
- **Confidence:** high

### 22. A meal card written after the first working pays no meals

- **Where:** `src/modules/payroll/src/runs.rs:616`
- **What happens:** October is worked out while a person's card has no meal. A card with 100 a day from 1 October is added and **Work out** pressed again. The line keeps its meal days from the first working, 0, so the meal is 0.00 and not 2,200.00.
- **Code:**

```rust
None => match kept {
    Some(line) => line.meal_days,
    None if card.meal_daily > Decimal::ZERO || card.travel_daily > Decimal::ZERO => {
        working_days(&week, &holidays, from, last)?
    }
    None => 0,
```

- **Tried to refute:** Days that were typed are meant to be kept. But the line does not record whether they were typed or counted, so a counted 0 is kept as if somebody had typed it. The person can type the days by hand, if they notice.
- **Fix size:** small: mark typed days, and count the others again.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn a_meal_card_written_after_the_first_working_pays_its_meals() -> Result<()> {
    let (_db, _handle, owner) = setup("UTC", "2026-10-14T09:00:00Z").await?;
    let (_, card) = employee(&owner).await?;
    let run = runs::create(&owner, NewRun { month: "2026-10".into() }).await?;
    let first = runs::work_out(
        &owner,
        At { id: run.row.id.clone(), version: run.row.version },
    )
    .await?;
    cards::create(
        &owner,
        NewCard {
            employee: card.clone(),
            from_on: "2026-10-01".into(),
            gross: d("30000"),
            meal_daily: Some(d("100")),
            travel_daily: None,
            disability: None,
            note: None,
        },
    )
    .await?;
    let again = runs::work_out(
        &owner,
        At { id: first.row.id.clone(), version: first.row.version },
    )
    .await?;
    let line = &again.lines[0];
    // October 2026 has twenty-two days from Monday to Friday.
    assert_eq!((line.meal_days, line.meal_cash), (22, d("2200")));
    Ok(())
}
```

Failing line:

```
left: (0, 0)
right: (22, 2200)
```
- **Confidence:** high

### 23. A bonus typed on a payslip with overtime is swallowed

- **Where:** `src/modules/payroll/src/runs.rs:633`
- **What happens:** **Change** asks for **Paid beside the wage** in an empty box. On a line with 450.00 of overtime, a bonus of 100 leaves 450.00: the 100 is gone and nothing refuses it. Typing 500 adds 50.
- **Code:**

```rust
let already = kept.map(|line| line.overtime_pay).unwrap_or_default();
let typed_extra = stored_extra
    .map(|extra| (extra - already).max(Decimal::ZERO))
    .unwrap_or_default();
```

- **Tried to refute:** A comment reads the typed figure as the whole extra, overtime included. Even so 100 is neither stored nor refused, and the box does not say it. The help tells the person to put an unpaid amount in the extra pay, which is this. For a month worked out again the subtraction is right.
- **Fix size:** small: take what is typed as beside the overtime, or refuse less than the overtime and say why.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn a_bonus_smaller_than_the_overtime_is_not_swallowed() -> Result<()> {
    let (_db, handle, owner) = setup("UTC", "2026-10-14T09:00:00Z").await?;
    let (person, card) = employee(&owner).await?;
    for day in WEEK {
        shift(
            &handle,
            &person,
            (day, &format!("{day}T08:00:00Z")),
            (day, &format!("{day}T16:00:00Z")),
        )
        .await?;
    }
    let line = payslip(&owner, &card, "2026-10").await?;
    assert_eq!(line.overtime_pay, d("450.00"));
    let changed = runs::change_line(
        &owner,
        LineChange {
            id: line.id.clone(),
            extra: Some(Some(d("100"))),
            meal_days: None,
        },
    )
    .await?;
    assert_eq!(changed.extra, d("550.00"), "100 typed beside 450 of overtime");
    Ok(())
}
```

Failing line:

```
100 typed beside 450 of overtime
left: 450
right: 550.00
```
- **Confidence:** high on the lost amount, medium on which reading is meant

### 24. Overtime turned into leave replaces what was turned before, and is paid as well

- **Where:** `src/modules/attendance/src/overtime.rs:564`
- **What happens:** The overtime of 5 to 11 October turned into leave gives three hours. That of 12 to 18 October gives three more, and the year's allocation is three, not six. Payroll does not know of either and pays the same hours in money.
- **Code:**

```rust
"UPSERT type::record('leave_allocation', [$person, 'compensatory', $year]) SET
     person = type::record('app_user', $person), leave_type = 'compensatory',
     year = $year, hours = <decimal>$hours, days = <decimal>$days,
     note = $note, version = (version ?? 0) + 1;",
```

- **Tried to refute:** The annual grant next door adds to what is there, and the README says why. Nothing refuses a second range or keeps which were turned, and payroll reads nothing of the compensatory type. The action is on no screen yet, so it is reached through the API or the assistant.
- **Fix size:** medium: a row for each range turned, the allocation their sum, and payroll leaving those hours out.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn a_second_range_turned_into_leave_adds_to_the_first() -> Result<()> {
    let (_db, handle, mia, _) = acme("2026-11-02T09:00:00Z").await?;
    let me = mia.actor().to_string();
    for day in 5..=10 {
        worked(&handle, &me, &format!("2026-10-{day:02}"), "08:00", "16:00").await?;
    }
    for day in 12..=17 {
        worked(&handle, &me, &format!("2026-10-{day:02}"), "08:00", "16:00").await?;
    }
    for (first, last) in [("2026-10-05", "2026-10-11"), ("2026-10-12", "2026-10-18")] {
        overtime::turn_into_leave(
            &mia,
            ToLeave {
                person: None,
                from: first.into(),
                to: last.into(),
                year: Some(2026),
            },
        )
        .await?;
    }
    let kept = leave_types::allocations(&mia, None, Some(2026)).await?;
    assert_eq!(kept[0].hours, Decimal::from(6), "three hours and three hours");
    Ok(())
}
```

Failing line:

```
three hours and three hours
left: 3
right: 6
```

Paid as well, RUN:

```rust
#[tokio::test]
async fn overtime_taken_as_leave_is_not_paid_again() -> Result<()> {
    let (_db, handle, owner) = setup("UTC", "2026-10-14T09:00:00Z").await?;
    let (person, card) = employee(&owner).await?;
    for day in WEEK {
        shift(
            &handle,
            &person,
            (day, &format!("{day}T08:00:00Z")),
            (day, &format!("{day}T16:00:00Z")),
        )
        .await?;
    }
    xlarge_module_attendance::overtime::turn_into_leave(
        &owner,
        serde_json::from_value(serde_json::json!({
            "person": "ben@acme.test", "from": "2026-10-05", "to": "2026-10-11",
        }))
        .expect("what to turn"),
    )
    .await?;
    let line = payslip(&owner, &card, "2026-10").await?;
    assert_eq!(line.overtime_pay, d("0"), "three hours are leave already");
    Ok(())
}
```

```
three hours are leave already
left: 450
right: 0
```
- **Confidence:** high on the first, medium on the second (whether payroll should know is a decision)

### 25. The despatch advice writes grams, tonnes and square metres as pieces

- **Where:** `src/modules/edocument/src/despatch.rs:851`
- **What happens:** 500 G on a delivery is written to the UBL-TR despatch file as `C62`, 500 pieces; the invoice of the same goods writes `GRM`. MG, TON, ML, M2, M3, HOUR and DAY are lost the same way. The file is kept as first written, so it stays wrong.
- **Code:**

```rust
match unit.unwrap_or("").to_ascii_uppercase().as_str() {
    "KG" => "KGM",
    "L" => "LTR",
    "M" => "MTR",
    _ => "C62",
}
```

- **Tried to refute:** `invoice/src/ubl.rs:61` and `invoice/src/files/shared.rs:167` have the full list; this is a shorter third copy. G is a seeded unit. The module's checks ask only that a unit code is there.
- **Fix size:** small: use invoice's list.
- **Proof:** RUN.

```rust
#[test]
fn a_despatch_writes_grams_as_grams() -> Result<()> {
    let party = |name| PartyOf {
        tax_number: Some("1234567890"),
        name,
        district: Some("Konak"),
        city: Some("Izmir"),
        zip: Some("35250"),
        country: "TR",
        ..PartyOf::default()
    };
    for (unit, code) in [("KG", "KGM"), ("G", "GRM"), ("ML", "MLT"), ("M2", "MTK"), ("TON", "TNE")] {
        let xml = despatch::document(&Note {
            id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".into(),
            number: "EIR2026000000001".into(),
            shipped_on: "2026-09-30".into(),
            shipped_at: "09:30:00".into(),
            customer: party("Deniz Su"),
            supplier: party("Acme"),
            carried: Carried::default(),
            lines: vec![NoteLine {
                position: 1,
                description: "Powder".into(),
                qty: Decimal::from(500),
                unit: Some(unit.into()),
            }],
        })?;
        assert!(
            xml.contains(&format!(r#"unitCode="{code}">500<"#)),
            "500 {unit} is written {}",
            xml.split("<cbc:DeliveredQuantity ").nth(1).unwrap_or_default()
                .split("</").next().unwrap_or_default()
        );
    }
    Ok(())
}
```

Failing line:

```
500 G is written unitCode="C62">500
```
- **Confidence:** high

### 26. Two suppliers with the same invoice number share one Peppol draft

- **Where:** `src/modules/edocument/src/peppol.rs:481`, `src/modules/edocument/src/network.rs:336`
- **What happens:** Where a file has no `cbc:UUID`, the draft's unique key falls back to the bare invoice number. The second supplier with an invoice `1001` meets the unique index, and their document is tied to the first supplier's draft. Theirs is never drafted.
- **Code:**

```rust
let uuid = tag(head, "cbc:UUID")
    .map(|text| text.trim().to_string())
    .filter(|text| !text.is_empty())
    .unwrap_or_else(|| number.clone());
```

- **Tried to refute:** The index is on company and uuid, and `kept_draft` looks up by uuid alone. Hidden today by the first finding: it shows once files are read.
- **Fix size:** small: put the sender into the fallback key.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn two_suppliers_with_one_number_are_two_drafts() -> Result<()> {
    wired();
    let handle = ready().await?;
    let plain = |xml: String| {
        xml.replace(r#" currencyID="EUR""#, "")
            .replace(r#" unitCode="C62""#, "")
    };
    put("found-two", "F-2", plain(bis("Acme GmbH", "DE123456789", "1001")));
    let receiver = put("found-two", "F-3", plain(bis("Brava SpA", "IT12345678901", "1001")));
    let rows = network::receive_from(&handle, &receiver).await?;
    assert_eq!(rows.len(), 2);
    let names: Vec<String> = handle
        .conn()
        .query("SELECT VALUE supplier_name FROM edocument_draft ORDER BY supplier_name")
        .await?
        .take(0)?;
    assert_eq!(names, ["Acme GmbH", "Brava SpA"], "documents name {:?}",
        rows.iter().map(|row| row.draft.clone()).collect::<Vec<_>>());
    Ok(())
}
```

Failing line:

```
left: ["Acme GmbH"]
right: ["Acme GmbH", "Brava SpA"]
```

The attributes are taken out of the files here, so that they are read at all.
- **Confidence:** high

### 27. The week's clock lines stop at 300, and three more attendance lists stop without a word

- **Where:** `src/modules/attendance/src/clock.rs:422`; also `leave.rs:672` (200), `kiosk.rs:160` (200), `roster.rs:203` (50)
- **What happens:** **Clock lines** is the last week's. Sixteen people with in, break, back and out over five days write 320, so the first of the week falls off a manager's list and nothing says so. **Leave** stops at the 200 newest requests: an older one still waiting is seen only by searching its person. The kiosk's day stops at 200. Handovers stop at the 50 newest, and the picker of **Acknowledge a handover** searches only among those, so an older note can be neither seen nor picked.
- **Code:**

```rust
ORDER BY at DESC LIMIT 300"
```

```rust

fn page<T: Serialize>(rows: &[T]) -> Result<serde_json::Value> {
    Ok(serde_json::json!({ "rows": out(&rows)?, "next": null }))
```

- **Tried to refute:** The answer's `next` is always null, and the web client reads `nextCursor`. No comment or help text gives the limits. Lines and requests are searched inside the query, handovers after the limit.
- **Fix size:** medium: page the four with the platform's `page::read`, and search handovers in the query.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn the_week_s_clock_lines_are_all_there_or_say_they_are_not() -> Result<()> {
    let (_db, handle, mia, ada) = acme("2026-10-09T20:00:00Z").await?;
    handle
        .conn()
        .query(
            "FOR $n IN 0..301 {
                 CREATE clock_line SET person = type::record('app_user', $person), kind = 'in',
                     at = d'2026-10-05T08:00:00Z' + duration::from_mins($n), day = '2026-10-05',
                     by = type::record('app_user', $person);
             };",
        )
        .bind(("person", ada.actor().to_string()))
        .await?
        .check()?;
    let answer = asked(&mia, "attendance.lines", serde_json::json!({})).await?;
    let rows = answer["rows"].as_array().expect("rows").len();
    assert!(
        rows == 301 || !answer["next"].is_null() || !answer["next_cursor"].is_null(),
        "{rows} of 301 rows, and nothing says there is more"
    );
    Ok(())
}
```

Failing line:

```
300 of 301 rows, and nothing says there is more
```

Handovers, RUN:

```rust
#[tokio::test]
async fn a_handover_is_found_by_its_words_however_many_came_after() -> Result<()> {
    let (_db, handle, mia, _) = acme("2026-10-09T20:00:00Z").await?;
    roster::add_shift(
        &mia,
        from(serde_json::json!({ "name": "Day", "starts": "08:00", "ends": "16:00" })),
    )
    .await?;
    handle
        .conn()
        .query(
            "LET $shift = (SELECT VALUE id FROM shift)[0];
             FOR $n IN 0..51 {
                 CREATE handover SET shift = $shift, day = '2026-10-05',
                     note = IF $n = 0 { 'Oven two runs hot' } ELSE { 'Nothing to say' },
                     at = d'2026-10-05T08:00:00Z' + duration::from_mins($n),
                     by = type::record('app_user', $me);
             };",
        )
        .bind(("me", mia.actor().to_string()))
        .await?
        .check()?;
    let found = asked(
        &mia,
        "attendance.handovers",
        serde_json::json!({ "query": "oven" }),
    )
    .await?;
    assert_eq!(found["rows"].as_array().expect("rows").len(), 1);
    Ok(())
}
```

```
left: 0
right: 1
```

The requests' and the kiosk's limits: read only.
- **Confidence:** high

### 28. Annual leave granted by its type is not in the person's balance

- **Where:** `src/modules/attendance/src/leave_types.rs:221`
- **What happens:** **Grant leave** on **Leave types and allocations** offers annual leave. 14 days granted there stand in that screen's table, while the person's **My leave** says 0 granted. The balance reads another table, which only **Grant leave days** on the **Leave** screen writes, and that one does not reach the allocations.
- **Code:**

```rust
"UPSERT type::record('leave_allocation', [$person, $type, $year]) SET
     person = type::record('app_user', $person), leave_type = $type,
     year = $year, days = <decimal>$days, hours = <decimal>$hours,
```

- **Tried to refute:** The statutory grant writes both tables in one transaction, and the README keeps it as a rule. One help article says to use **Grant leave days** for annual leave; the article about this screen does not say that annual granted here is not counted.
- **Fix size:** small: write both for the annual type, or leave annual out of the choice.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn annual_leave_granted_by_its_type_is_in_the_balance() -> Result<()> {
    let (_db, handle, mia, ada) = acme("2026-10-09T20:00:00Z").await?;
    leave_types::allocate(
        &mia,
        from(serde_json::json!({
            "person": "ada@example.com", "leaveType": "annual", "year": 2026, "days": "14",
        })),
    )
    .await?;
    let balance = leave::balance(&handle, ada.actor(), 2026).await?;
    assert_eq!(balance.granted, Decimal::from(14));
    Ok(())
}
```

Failing line:

```
left: 0
right: 14
```
- **Confidence:** medium

### 29. The clock's week counts a forgotten clock-out for days

- **Where:** `src/modules/attendance/src/clock.rs:197`
- **What happens:** In on Monday at 08:00, out pressed on Wednesday at 08:00. **My clock** says 2,880 minutes this week; the module's own rule for overtime gives 960, to Monday's midnight.
- **Code:**

```rust
today_minutes: worked(&todays, now),
week_minutes: worked(&week, now),
```

- **Tried to refute:** The README says overtime and the clock "read the same lines by the same rules" and that a clock-out pressed days later does not stretch the shift. `overtime::day_minutes` keeps that; `clock::worked` adds the whole span.
- **Fix size:** small: take the week from `day_minutes`.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn the_clock_s_week_counts_a_forgotten_out_as_overtime_does() -> Result<()> {
    let (_db, handle, _, ada) = acme("2026-10-07T09:00:00Z").await?;
    punch(&handle, ada.actor(), "2026-10-05", "08:00", "in").await?;
    punch(&handle, ada.actor(), "2026-10-07", "08:00", "out").await?;
    let shown = clock::clock(&ada).await?;
    assert_eq!(shown.week_minutes, 16 * 60);
    Ok(())
}
```

Failing line:

```
left: 2880
right: 960
```
- **Confidence:** high

### 30. A name with a dotted capital I is not found among leave requests

- **Where:** `src/modules/attendance/src/leave.rs:681`, `src/modules/attendance/src/clock.rs:428`
- **What happens:** A manager types `ipek`, and the request of a person whose name begins with the Turkish dotted capital I is not listed. The clock lines' search, over addresses, folds the same way.
- **Code:**

```rust
query
    .map(str::trim)
    .filter(|q| !q.is_empty())
    .map(str::to_lowercase),
```

- **Tried to refute:** `docs/module-contract.md` says to fold with `fn::fold_key`, never in Rust, and names this letter. The module's searches of types, shifts, handovers and grants use the fold.
- **Fix size:** small: `fn::fold_key` on both sides.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn a_turkish_name_is_found_among_the_leave_requests() -> Result<()> {
    let (_db, handle, _, ada) = acme("2026-10-09T20:00:00Z").await?;
    leave::ask(
        &ada,
        from(serde_json::json!({ "kind": "unpaid", "from": "2026-10-12", "to": "2026-10-12" })),
    )
    .await?;
    handle
        .conn()
        .query("UPDATE app_user SET name = $name WHERE email = 'ada@example.com'")
        .bind(("name", "\u{130}pek Demir".to_string()))
        .await?
        .check()?;
    let found = leave::requests(&handle, None, None, Some("ipek")).await?;
    assert_eq!(found.len(), 1);
    Ok(())
}
```

Failing line:

```
left: 0
right: 1
```
- **Confidence:** high

### 31. Who is absent ignores the workspace's calendar

- **Where:** `src/modules/attendance/src/whereabouts.rs:211`
- **What happens:** A workspace whose calendar works Tuesday to Saturday opens **Who is where** on Saturday: it is no working day and nobody is absent, though somebody expected at the office did not come. On Monday it is the other way round.
- **Code:**

```rust
let works = settings
    .working_days
    .contains(&date.weekday().number_from_monday())
    && !settings.holidays.contains(&day);
```

- **Tried to refute:** `published::working_days` and the counting of leave take the resource calendar first; this screen reads only the settings. A calendar is written by an action with no screen yet, so few workspaces have one today.
- **Fix size:** small: ask `published::working_days`, or the person's own calendar.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn who_is_absent_follows_the_workspace_s_calendar() -> Result<()> {
    let (_db, handle, mia, _) = acme("2026-10-10T12:00:00Z").await?;
    calendar::save(&mia, office(None, &[2, 3, 4, 5, 6])).await?;
    assert_eq!(published::working_days(&handle).await?.0, [2, 3, 4, 5, 6]);
    whereabouts::set_rule(
        &mia,
        from(serde_json::json!({
            "person": "ada@example.com", "weekday": 6, "location": "office" })),
    )
    .await?;
    let presence = whereabouts::presence(&mia).await?;
    assert_eq!((&presence["workingDay"], &presence["absent"]), (&true.into(), &1.into()));
    Ok(())
}
```

Failing line:

```
left: (Bool(false), Number(0))
right: (Bool(true), Number(1))
```
- **Confidence:** medium

### 32. A work centre closed on a day still has its minutes that day

- **Where:** `src/modules/attendance/src/published.rs:139`
- **What happens:** A press's calendar is marked closed on 13 October (`attendance.add_resource_leave`). Manufacturing asks for that date's minutes and is told 480, so orders are planned onto a machine that is shut.
- **Code:**

```rust
Ok(bound.map(|bound| crate::calendar::minutes_of_weekday(&bound.hours, weekday)))
```

- **Tried to refute:** A comment on `minutes_of_weekday` says leave is not in it because leave is a date. `centre_minutes` is given the date and drops it. Both callers (`manufacturing/src/making/ordering.rs:253`, `confirming.rs:97`) pass a day.
- **Fix size:** small: count that day with `working_hours`.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn a_centre_closed_on_a_day_has_no_minutes_that_day() -> Result<()> {
    let (_db, handle, mia, _) = acme("2026-10-09T20:00:00Z").await?;
    let kept = calendar::save(&mia, office(Some("press-1"), &[1, 2, 3, 4, 5])).await?;
    calendar::add_leave(
        &mia,
        from(serde_json::json!({
            "calendar": kept.id, "from": "2026-10-13T00:00", "to": "2026-10-14T00:00" })),
    )
    .await?;
    let minutes = published::centre_minutes(&handle, "press-1", "press-1", "2026-10-13").await?;
    assert_eq!(minutes, Some(0));
    Ok(())
}
```

Failing line:

```
left: Some(480)
right: Some(0)
```
- **Confidence:** high

### 33. Reading the Peppol answers again writes them again

- **Where:** `src/modules/edocument/src/network.rs:548`
- **What happens:** Each press of **Read the answers** stores every message the access point holds as new rows, so a rejection read three times is three. The table does not show which document a message is about, and a rejection of an invoice we sent does not move that document's state.
- **Code:**

```rust
for message in messages {
    out.push(
        write_response(
            handle,
            &local.document,
            "received",
```

- **Tried to refute:** `account_peppol_response_of` is not a unique index, and `created_at` is the moment of writing. `respond` moves the document's state; `receive_responses` does not.
- **Fix size:** small: one row for each message, the sent document's state moved, and a document column.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn reading_the_answers_twice_keeps_each_once() -> Result<()> {
    wired();
    let handle = ready().await?;
    let receiver = Participant {
        scheme: "0088".into(),
        id: "8690000000024".into(),
    };
    network::receive_from(&handle, &receiver).await?;
    network::receive_responses(&handle, "R-1").await?;
    network::receive_responses(&handle, "R-1").await?;
    assert_eq!(network::screen(&handle).await?.responses.len(), 1);
    Ok(())
}
```

Failing line:

```
left: 2
right: 1
```

The unmoved state and the missing column: read only.
- **Confidence:** high

### 34. An objective's owner and title cannot be changed on its screen

- **Where:** `src/modules/okr/surfaces/objective.toml:123`
- **What happens:** When the owner leaves, or the title has a mistake, the screen offers no way to change either, though `okr.update` takes both. An objective cannot be deleted.
- **Code:**

```toml
{ field = "ownerName", label = "okr.field.owner" },
{ field = "period", label = "okr.field.period", edit = { input = "text", example = "okr.example.period" } },
```

- **Tried to refute:** Period and description have an `edit` in the same table, and no other okr screen sends `okr.update`. A picker in such a row is used elsewhere (`crm/surfaces/lead.toml:84`).
- **Fix size:** small: an `edit` for the owner and a title row.
- **Proof:** read only, no test was run: it is a missing control.
- **Confidence:** high

### 35. An objective's period is searched in the letters it was typed in

- **Where:** `src/modules/okr/src/goals.rs:157`
- **What happens:** `2026-q4` is taken when an objective is written, and stored as `2026-Q4`. Typed in the list's period box, it finds nothing.
- **Code:**

```rust
// A year shows its quarters too.
conditions.push("string::starts_with(period, $period)");
binds.push(("period", serde_json::json!(period)));
```

- **Tried to refute:** `a_period` puts a written period in capitals; the filter does not.
- **Fix size:** small: the same capitals in the filter.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn found_7b_a_period_typed_in_small_letters_finds_its_objectives() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    // Written with the same small letters, and taken.
    goals::create(&mia, objective("Ship the quarter", None)).await?;
    let found = goals::list(
        &mia,
        ObjectiveFilter {
            period: Some("2026-q4".into()),
            ..ObjectiveFilter::default()
        },
    )
    .await?;
    assert_eq!(found.rows.len(), 1);
    Ok(())
}
```

Failing line:

```
left: 0
right: 1
```
- **Confidence:** high

### 36. A leave type switched off can still be asked for

- **Where:** `src/modules/attendance/src/leave.rs:324`
- **What happens:** With `active` false a type leaves the picker of ordinary staff, but a request that names it is taken, from a page opened before for instance. A manager's own picker still offers it.
- **Code:**

```rust
let kept_type = crate::leave_types::types(ctx.handle(), true)
    .await?
    .into_iter()
    .find(|kept| kept.key == kind);
```

- **Tried to refute:** The `true` asks for inactive types too. A shift not in use is refused in the same module. The help says the screen cannot switch a type off, so it takes the API.
- **Fix size:** small: refuse an inactive type.
- **Proof:** RUN.

```rust
#[tokio::test]
async fn a_leave_type_switched_off_is_not_asked_for() -> Result<()> {
    let (_db, _handle, mia, ada) = acme("2026-10-09T20:00:00Z").await?;
    leave_types::save(
        &mia,
        from(serde_json::json!({ "key": "moving", "name": "Moving", "active": false })),
    )
    .await?;
    let asked = leave::ask(
        &ada,
        from(serde_json::json!({ "kind": "moving", "from": "2026-10-12", "to": "2026-10-12" })),
    )
    .await;
    assert!(asked.is_err(), "asked for: {:?}", asked.map(|one| one.row.state));
    Ok(())
}
```

Failing line:

```
asked for: Ok("asked")
```
- **Confidence:** medium

### 37. "Needs a document" on a leave type does nothing

- **Where:** `src/modules/attendance/src/leave_types.rs:134`
- **What happens:** Six seeded types say they need a document. The leave form has no place for one, the request keeps none, and the manager who approves is not told one is due.
- **Code:**

```rust
paid = $paid ?? true, requires_document = $document ?? false,
```

- **Tried to refute:** Every use of the field in the source stores it or hands it back. An allocation takes a document, but a manager writes that, and nothing ties it to a request. The types table does not show the switch.
- **Fix size:** medium: a file on the request, asked for or mentioned at the approval.
- **Proof:** read only, no test was run: nothing reads the field.
- **Confidence:** medium

## What was read

### purchase, customer_portal, service, visitors

Read in full: the source, schema, screens, README, English help and English texts of customer_portal, service and visitors, with their tests; the README, schema, screens and English help of purchase, and its source except for a part of `src/rfqs.rs` (roughly lines 330 to 375: moving, opening and closing a request).

Not read in full: purchase's tests (`rules.rs` in part; `company.rs`, `matrix.rs`, the intercompany files and `company_links.rs` mostly by name), purchase's texts, one part of its schema (about lines 995 to 1040, the intercompany payment), the Turkish and German help and texts of all four modules, and the changes of the newest commits, of which only the summary was looked at.

### attendance, edocument, okr, payroll

Read in full: the four modules' `schema.surql`, `extends.surql`, `module.toml`, surfaces, English help, READMEs and `src/`, except the parts named next; the callers of what attendance publishes in payroll and manufacturing; purchase's supplier invoice entry up to its write; the delivery source in stock.

Not read in full: the last lines of `attendance/src/actions.rs` (the calendar, work row and overtime entries) and of `attendance/src/lib.rs`; the German and Turkish help and dictionaries; `payroll/rates/*.toml`, so the published figures were not checked against their sources. Of the tests, read in full: okr, edocument `peppol.rs`, attendance `leave_178.rs`. The other test files were read where a finding or a candidate touched them and by their test names otherwise. The browser walks were not read, apart from okr's. Employees, personnel and project were read only at the functions these modules call. The commits before were read by title and list of files, not by every diff.

## Dropped

### purchase, customer_portal, service, visitors

- Orders, addresses and shared projects in the portal: no silent limit found.
- Technicians' week and My day stop at 2000 jobs: deliberate and tested.
- Rescheduling a job clears its technician: the screen sends only what was touched.
- Planning form without site and shelf: the help says to check them on the job.
- A visit's host cannot be changed on its screen: nothing promises it.
- Past expected visits are not in the Expected list: documented.
- The visitors' sweep and the UTC day: it uses the workspace's own day.
- The cheapest offer of a request with several products compares the first product only: an existing test asks for exactly that.
- An order set to be billed by the quantity ordered still bills what arrived: the README can be read either way.
- A second order from one request when two people press at once: leaves a stray draft; read only and rare.
- A request for approval stays pending after an order is taken back to draft: its yes changes nothing.
- A held supplier invoice uses the company worked in: read only, not proved.
- A sign-up marked as mailed before the message is queued: needs the queue itself to fail.
- A negative returned amount after a debit note: no reader of the field was found.
- No control on a screen for taking an order line off: a missing feature; named under the shared position above.

### attendance, edocument, okr, payroll

- Hours of leave on a weekend are not refused: the help says only whole and half days are held to working days.
- A shortened leave keeps its "ending at noon" for the new last day: may be meant, and nothing says either way.
- A leave over New Year counts whole in the year it begins: the code and the help say "of that year" and nothing more exact.
- The clock's "today" is 0 after midnight on a night shift: the README gives a shift to the day it began.
- The clock-correction form cannot name the line it puts right: the help says it only adds a missing entry.
- An hour of leave shows the person as on leave all day: a matter of taste, nothing promises otherwise.
- Saving an existing leave type resets the boxes left empty: the help says reusing a key changes that type.
- A value can be written for an archived objective: only a new key result is promised to be refused.
- `okr.remove_key_result` answers "removed 0" on any error of its first read: true only when the database fails.
- A key result's `more` (history past 500) is on no part of its screen: real, but no key result gets there soon.
- A payroll card list of 5000 and a run list of 600: far past any real size.
- Another company's payslip of the same month is not in the tax base: the module says a month's own lines count only for divided weeks.
- `unescape` in `despatch.rs` reads `&amp;lt;` as `<`: only its own files are read there.
- The Peppol screen shows 50 documents and 50 messages: its comment calls them the latest.
- The Peppol forms ask for a typed invoice id and document id: the labels say so; a picker would be better.
