# Modules 2: reading report

Modules: bank, departments, helpdesk, lunch, meetings, project, stats, stock.

Read at `main` of yerly-tech/xlarge, commit `ded65fa73cc3f01a22df151e1992e71e11c2dc13` (2026-12-30). No product code was changed.

44 findings: 43 have a temporary test that states the right behaviour, was run and fails today; 1 were only read. Each entry says which, and names any part of it that was only read. A few turn on what was intended, and they say so. The temporary tests are quoted here and are not in the repository.

## In short

1. The pick list confuses two products without batches on one shelf; a kit is shipped without its part (test run, high)
2. The stock value counts only the size that moved last (test run, high)
3. A line added while a transfer is being sent makes goods from nothing when it is received (test run, high)
4. Freight on a size is posted to the books and to no goods (test run, high)
5. Freight posted after the goods were sold is charged to the next receipt (test run, high)
6. After goods with and without a price are mixed, the last ones leave at no cost (test run, high)
7. Shelf life, use, removal and alert days cannot be saved from the product card (test run, high)
8. Reserving twice at the same moment holds more than the line needs (test run, high)
9. An order in tonnes ships as many kilograms (test run, medium)
10. A refused receipt of serials has already received some of them (test run, high)
11. Production and made-to-order sales do not work in a second company (test run, high)
12. A package that cannot be moved is half moved, and then cannot be moved at all (test run, high)
13. Putting a size away stops the orders already taken for it (test run, high)
14. A made-to-order line added after the order was confirmed is asked for by nobody (test run, high)
15. Goods sent out by the route are offered for shipping again (test run, high)
16. The pick list offers goods held for another order (test run, medium)
17. Goods in a transfer on its way are missing from the stock value (test run, medium)
18. Posting freight changes the value of days gone by (test run, high)
19. Two charges at once put two shipping lines on the order (test run, high)
20. The steps form switches the quality check off (test run, high)
21. The product's stock card overwrites a colleague's change without a word (test run, high)
22. A cancelled order's open request can still be handed on (test run, high)
23. Smaller: the low-stock bell stays silent after a reorder point was removed and set again (test run, high)
24. Smaller: one transfer named twice doubles the pick list; the same goods go into two packages (test run, high)
25. Smaller: shipping one line wants the batch code in its exact capitals (test run, high)
26. Smaller: one request handed on twice at once buys twice (read only, medium)
27. Hours billed from an order line lose the order's currency and the line's discount (test run, high)
28. A bank account cannot be changed or archived from its screen (test run, high)
29. A statement file with two accounts is loaded wholly onto one (test run, high)
30. A project's cost, invoiced and profit figures are shown a hundred times too large (test run, high)
31. An imported calendar file with a time zone lands at the wrong hour (test run, high)
32. The next occurrence of a repeating task goes back to the person it was taken from (test run, high)
33. A decimal comma in capability readings is taken as a subgroup (test run, high)
34. A calendar file refused halfway leaves its first events behind (test run, high)
35. An emptied box says saved and keeps the old value: article category, planned hours (test run, high)
36. A guest whose account was closed cannot be taken off a meeting (test run, high)
37. Somebody who cancels their lunch order cannot order again that day (test run, medium)
38. A failed notification is reported as a failed save (test run, high)
39. A foreign currency account cannot be added from the screen (test run, high)
40. Support tickets open with solved tickets under a "Not settled" filter (test run, high)
41. Names in a CAMT.053 file keep their XML escapes (test run, high)
42. Lunch prices are shown a hundred times too large (test run, high)
43. Hours already billed can be invoiced again with their order (test run, medium)
44. An amount of 1.500 in a CSV statement is read as one and a half (test run, medium)

## Findings: stock

The helpers the tests call (`ready`, `receive`, `sell`, `sized`, `freight`, `at_place`, ...) are thin wrappers over the module's public functions on an in-memory database seeded the way `tests/delivery.rs` does it. Three control tests (enough of both products on the shelf, freight on a product without sizes, reserving twice one after the other) pass. A few findings are about what the screens should mean rather than about a broken promise in the text; they say so.

### 1. The pick list confuses two products without batches on one shelf; a kit is shipped without its part

- **Where:** `src/modules/stock/src/delivery/picking.rs:142`
- **What happens:** An order has 10 bolts and 5 nuts, neither kept in batches, both on STOCK (10 and 5 there). The pick list takes the 10 bolts and then believes 10 of the nuts are gone too: nuts are left off and the note is written without them, although the card says 5 are reserved. It happens whenever what an earlier line took from the shelf is more than the later product has spare there. With a kit it is worse: the kit counts as shipped in full, a component is not on the note, nothing is left to ship, and the component stays held.
- **Code:**
```rust
    // What earlier lines of the same product already took from a batch.
    let mut taken: BTreeMap<(Option<String>, String), Decimal> = BTreeMap::new();
```
- **Tried to refute:** `taken` is keyed by batch and place only (lines 165, 192, 230); with no batch the key is `(None, STOCK)` for every product. The comment above it says "of the same product". The kit tests put 10 of each part on the shelf, so the overlap never shows. The transaction only checks that no line ships too much. The size is missing from the key too.
- **Fix size:** small: add the product and the size to the key
- **Proof:** RUN.
```rust
async fn t01_two_products_without_batches_on_one_shelf_are_both_picked() -> Result<()> {
    let world = ready().await?;
    receive(&world, "BOLT", "10", None).await?;
    receive(&world, "NUT", "5", None).await?;
    let id = sell(&world, &[("BOLT", "10", None, None), ("NUT", "5", None, None)]).await?;
    let view = delivery::reserve_order(&world.handle, &id, DAY).await?;
    assert_eq!(view.lines[1].reserved, d("5"), "the nuts are held");
    let nuts: Decimal = view
        .picks
        .iter()
        .filter(|pick| pick.sku == "NUT")
        .map(|pick| pick.qty)
        .sum();
    assert_eq!(nuts, d("5"), "the pick list leaves out nuts that are on the shelf");
    Ok(())
}

async fn t02_a_kit_is_not_shipped_without_a_component() -> Result<()> {
    let world = ready().await?;
    let (kit, bolt, nut) = (
        product_id(&world, "KIT").await?,
        product_id(&world, "BOLT").await?,
        product_id(&world, "NUT").await?,
    );
    let part = |component: String, sku: &str, qty: &str| KitPart {
        component,
        sku: sku.into(),
        name: sku.into(),
        qty: d(qty),
    };
    kits::set_kit(&world.handle, &kit, &[part(bolt, "BOLT", "2"), part(nut, "NUT", "1")]).await?;
    receive(&world, "BOLT", "10", None).await?;
    receive(&world, "NUT", "3", None).await?;
    let id = sell(&world, &[("KIT", "3", None, None)]).await?;
    delivery::reserve_order(&world.handle, &id, DAY).await?;
    let note = delivery::ship_order(&world.ctx, &id).await?;
    let after = delivery::view(&world.handle, &id, DAY).await?;
    let nuts: Decimal = note
        .lines
        .iter()
        .filter(|line| line.sku == "NUT")
        .map(|line| line.qty)
        .sum();
    assert_eq!(
        (after.lines[0].shipped, nuts),
        (d("3"), d("3")),
        "three kits counted as shipped, and the nuts on the note"
    );
    Ok(())
}
```
Failing line(s):
```
the pick list leaves out nuts that are on the shelf   left: 0   right: 5
three kits counted as shipped, and the nuts on the note   left: (3, 0)   right: (3, 3)
```
- **Confidence:** high

### 2. The stock value counts only the size that moved last

- **Where:** `src/modules/stock/src/worth.rs:161`, `src/modules/stock/src/worth.rs:259`
- **What happens:** A product sold in sizes has 5 of the default worth 50 and 3 of a size worth 90. The Stock value screen, its total and the overview say 90; the books hold 140 on account 153. The quantity is short in the same way.
- **Code:**
```rust
            .filter_map(|row| {
                let key = (row.product.clone(), row.company.clone());
                let last = last_by
                    .remove(&key)
                    .filter(|last| last.on_hand_qty > Decimal::ZERO)?;
```
- **Tried to refute:** Each size has its own running row (`$cost_key = record::id($m.variant ?? $m.product)` in the schema), and each cost line keeps what that size held. The value groups by product and company, keeps the latest line, and `remove` gives it to the first row of the product; the other sizes find nothing. The README says cost is per product or variant. No test values a product with sizes.
- **Fix size:** medium: group by size as well, then add the sizes of a product together (landed costs and bill shares need the same key)
- **Proof:** RUN.
```rust
async fn t03_the_stock_value_counts_every_size() -> Result<()> {
    let world = ready().await?;
    let (_, size) = sized(&world).await?;
    receive_size(&world, None, "5", "50").await?;
    receive_size(&world, Some(&size), "3", "90").await?;
    assert_eq!(running_value(&world).await?, d("140"));
    assert_eq!(shelves_value(&world).await?, d("140"), "the stock value screen");
    Ok(())
}
```
Failing line(s):
```
the stock value screen   left: 90   right: 140
```
- **Confidence:** high

### 3. A line added while a transfer is being sent makes goods from nothing when it is received

- **Where:** `src/modules/stock/src/transfers.rs:380`
- **What happens:** One person presses Send while another adds a line. Send has already read the lines, so the new line does not leave the shelf, but it is on the document. Receive reads the lines again and puts it on the second shelf: the stock total grows and the place in transit goes below nought, which nothing refuses.
- **Code:**
```rust
            .on_field("state"));
    }
    let lines = its_lines(handle, &id).await?;
    let _writer = company::write_company(handle, Some(&found.company))?;
    let (open, companies) = company::bound(handle);
```
- **Tried to refute:** The line event asks for a draft, but both transactions read `draft` and write no common row, so both commit. This is the race the stocktake closed in schema version 52 by moving `version` in both writes; the transfer has no such row. Only shelves are held at nought.
- **Fix size:** small: read the lines inside the step's transaction, and have adding a line write the transfer row so that the two meet
- **Proof:** RUN. The two calls run together in one process; it failed in the first round.
```rust
async fn t09_a_line_added_while_a_transfer_is_sent_is_sent_or_refused() -> Result<()> {
    let world = ready().await?;
    actions::add_location(
        &world.handle,
        NewLocation {
            code: "RACK".into(),
            name: "Rack".into(),
            kind: "internal".into(),
            issues_to_work: false,
            parent: None,
        },
    )
    .await?;
    receive(&world, "BOLT", "1000", None).await?;
    let line = |id: &str| NewTransferLine {
        id: id.to_string(),
        sku: "BOLT".into(),
        lot: None,
        qty: d("1"),
    };
    for round in 0..40u64 {
        let made = transfers::new_transfer(
            &world.ctx,
            NewTransfer {
                from: "STOCK".into(),
                to: "RACK".into(),
                note: None,
            },
        )
        .await?;
        transfers::add_line(&world.ctx, line(&made.id)).await?;
        let late = async {
            tokio::time::sleep(std::time::Duration::from_millis(round / 2)).await;
            transfers::add_line(&world.ctx, line(&made.id)).await
        };
        let (sent, _added) = tokio::join!(transfers::send(&world.ctx, &made.id), late);
        if sent.is_err() {
            continue;
        }
        transfers::receive(&world.ctx, &made.id).await?;
        let total = at_place(&world, "BOLT", "STOCK").await? + at_place(&world, "BOLT", "RACK").await?;
        assert_eq!(total, d("1000"), "round {round}: a transfer made goods");
    }
    Ok(())
}
```
Failing line(s):
```
round 0: a transfer made goods   left: 1001   right: 1000
```
- **Confidence:** high that it can happen; it needs two people within one moment

### 4. Freight on a size is posted to the books and to no goods

- **Where:** `src/modules/stock/src/landed.rs:335`
- **What happens:** A freight document names the receipt of a size. Posting says it worked and tells the books 30.00 on account 153, but the size's value does not move. The later sales of that size cost too little.
- **Code:**
```rust
             FOR $row IN $products {{
                 UPDATE stock_cost SET value = value + type::decimal($row.delta)
                 WHERE id = type::record('stock_cost',
                       IF $row.company = 'the' THEN $row.product
                       ELSE $row.product + ':' + $row.company END)
                   AND {READ_IN};
```
- **Tried to refute:** The update names the product's own row, and a size has a row under its own id, so it matches nothing (or raises the default size instead). `value_share.rs` does it right, with `record::id($variant ?? $product)`. Neither the line nor the document keeps the size, and the number of rows changed is not looked at.
- **Fix size:** small to medium: carry the size from the receipt move, and refuse when no row changed
- **Proof:** RUN. The same test without a size is a control.
```rust
async fn t04_a_landed_cost_reaches_the_size_it_names() -> Result<()> {
    let world = ready().await?;
    let (_, size) = sized(&world).await?;
    let line = receive_size(&world, Some(&size), "3", "90").await?;
    freight(&world, DAY, 3_000, vec![line]).await?;
    assert_eq!(running_value(&world).await?, d("120"), "90 and 30 of freight");
    Ok(())
}
```
Failing line(s):
```
90 and 30 of freight   left: 90   right: 120
```
- **Confidence:** high

### 5. Freight posted after the goods were sold is charged to the next receipt

- **Where:** `src/modules/stock/src/landed.rs:335`
- **What happens:** Ten units bought for 1000 are sold, then their freight of 20 arrives and is posted. The shelf is empty, so the value screen shows nothing while the books hold 20 on 153. The next ten bought for 1000 are then worth 1020.
- **Code:**
```rust
             FOR $row IN $products {{
                 UPDATE stock_cost SET value = value + type::decimal($row.delta)
                 WHERE id = type::record('stock_cost',
                       IF $row.company = 'the' THEN $row.product
                       ELSE $row.product + ':' + $row.company END)
                   AND {READ_IN};
```
- **Tried to refute:** The row stays with a quantity of nought and the event starts from its stored value (`LET $v = $c.value ?? 0dec`). The supplier's bill had the same question and answers it: "an empty shelf carries nothing" and the rest goes to the cost of goods (`value_share.rs`). The landed cost was not given that.
- **Fix size:** medium: use the same rule as `value_share.rs`
- **Proof:** RUN.
```rust
async fn t05_freight_on_goods_already_sold_is_not_the_next_receipts() -> Result<()> {
    let world = ready().await?;
    let line = receive(&world, "BOLT", "10", Some("1000")).await?;
    go(&world, "issue", "BOLT", "STOCK", "CUSTOMER", "10", None).await?;
    freight(&world, DAY, 2_000, vec![line]).await?;
    receive(&world, "BOLT", "10", Some("1000")).await?;
    let cost = actions::cost(&world.handle, "BOLT").await?;
    assert_eq!(cost.moving, Some(d("100")), "ten bought for a thousand");
    Ok(())
}
```
Failing line(s):
```
ten bought for a thousand   left: Some(102)   right: Some(100)
```
- **Confidence:** high that it happens; the right account for the part that left is the accountant's choice

### 6. After goods with and without a price are mixed, the last ones leave at no cost

- **Where:** `src/modules/stock/schema.surql:676`
- **What happens:** Ten units arrive with no price and ten for 100. Fifteen are delivered at 75, the last five at 0. The shelf is empty and worth nothing, but 25 stays on account 153 for good. Meanwhile the product reads as having no average.
- **Code:**
```surql
        -- Nothing left is worth nothing: a remainder of a division is not money.
        LET $nv = IF $nq <= 0dec THEN 0dec ELSE $v + $moved END;
        LET $left_unpriced = IF $nq <= 0dec THEN 0dec
                             ELSE ($c.unvalued ?? 0dec) + $unpriced END;
```
- **Tried to refute:** `unvalued` only ever grows until the shelf is empty: goods going out do not lower it. When it passes what is on hand the average becomes unknown and the lines cost nothing. The receiving form leaves the price optional, so the mix is ordinary. The upgrade part (line 1729) runs the same words.
- **Fix size:** medium: lower the unpriced quantity as goods leave, in both copies; what stands on old rows needs a decision
- **Proof:** RUN.
```rust
async fn t06_what_was_paid_leaves_with_the_goods() -> Result<()> {
    let world = ready().await?;
    receive(&world, "BOLT", "10", None).await?;
    receive(&world, "BOLT", "10", Some("100")).await?;
    go(&world, "issue", "BOLT", "STOCK", "CUSTOMER", "15", None).await?;
    go(&world, "issue", "BOLT", "STOCK", "CUSTOMER", "5", None).await?;
    let left: Vec<Decimal> = world
        .handle
        .conn()
        .query("SELECT VALUE value FROM stock_move_cost WHERE qty < 0dec ORDER BY at")
        .await?
        .take(0)?;
    let told: Decimal = left.iter().map(|value| value.abs()).sum();
    assert_eq!(told, d("100"), "the shelf is empty and the hundred paid went out: {left:?}");
    Ok(())
}
```
Failing line(s):
```
the shelf is empty and the hundred paid went out: [-75, 0]   left: 75   right: 100
```
- **Confidence:** high

### 7. Shelf life, use, removal and alert days cannot be saved from the product card

- **Where:** `src/modules/stock/src/levels.rs:256`
- **What happens:** On the product's Stock card a person clicks Default shelf life, types 365 and presses Enter. It is refused as badly formed. The same for the use, removal and alert days, the four whole-number boxes of the card.
- **Code:**
```rust
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub shelf_life_days: Option<Option<i64>>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub use_days: Option<Option<i64>>,
```
- **Tried to refute:** A number box sends the text typed (`"365"`): `detail.tsx` sends what `fieldFigure` returns, a string, and the module contract says to read it with `wire::mentioned_whole`. These four use `wire::mentioned` over an integer, which refuses text. The module's own tests set them in Rust, never through the action. An emptied box sends null, so the reader must keep taking that.
- **Fix size:** small: a reader that takes the number, its text or null for these four
- **Proof:** RUN. The action was called as the client calls it; the browser itself was only read.
```rust
async fn t12_the_shelf_life_typed_on_the_card_is_kept() -> Result<()> {
    let world = ready().await?;
    let id = product_id(&world, "BOLT").await?;
    let saved = registry()?
        .call(
            &world.ctx,
            "stock.set_product_stock",
            json!({ "id": id, "version": 0, "shelfLifeDays": "365" }),
        )
        .await;
    assert_eq!(saved.map(|saved| saved["shelfLifeDays"].clone()).map_err(|err| (err.code, err.field)), Ok(json!(365)));
    Ok(())
}
```
Failing line(s):
```
left: Err(("action.bad_input", Some("shelfLifeDays")))   right: Ok(Number(365))
```
- **Confidence:** high

### 8. Reserving twice at the same moment holds more than the line needs

- **Where:** `src/modules/stock/src/delivery/reserving.rs:234`
- **What happens:** Two people press Reserve what is free, or one presses while the confirmation is still reserving. Each works out that 6 are missing and each adds 6. Goods other orders need are then held for nobody, and stay held after this order has shipped.
- **Code:**
```rust
        let needs = state.to_ship - state.reserved;
        if needs <= Decimal::ZERO {
            continue;
        }
```
- **Tried to refute:** The need is worked out in one read and `hold` adds to the row in another transaction (`qty = (qty ?? 0dec) + ...`). The schema compares the total with the shelf, not with the line. The same gap lets a hold land after the order was cancelled (read only).
- **Fix size:** small to medium: work out the need inside the write, and ask there whether the order is still confirmed
- **Proof:** RUN. Four calls together; one after the other is a control.
```rust
async fn t08_reserving_at_once_holds_no_more_than_the_line_needs() -> Result<()> {
    let world = ready().await?;
    receive(&world, "BOLT", "100", None).await?;
    let id = sell(&world, &[("BOLT", "6", None, None)]).await?;
    let one = || delivery::reserve_order(&world.handle, &id, DAY);
    let _ = tokio::join!(one(), one(), one(), one());
    let view = delivery::view(&world.handle, &id, DAY).await?;
    assert_eq!(view.lines[0].reserved, d("6"), "six ordered");
    Ok(())
}
```
Failing line(s):
```
six ordered   left: 18   right: 6
```
- **Confidence:** high that it happens; it needs two at once

### 9. An order in tonnes ships as many kilograms

- **Where:** `src/modules/stock/src/delivery/reserving.rs:96`
- **What happens:** A product is counted in KG. An order line says 2 and its unit is changed to TON on the order line's screen. Stock holds, picks and ships 2, and the note prints 2 KG.
- **Code:**
```rust
            to_ship: if ships {
                (line.qty - shipped).max(Decimal::ZERO)
            } else {
                Decimal::ZERO
            },
```
- **Tried to refute:** Sales keeps the unit as free text and `order_to_deliver` hands it over beside the number; stock shows it and never converts it. The direct-shipment path in the same module does convert it (`unit: line.unit.clone()`, `src/routes/demand.rs:168`), and so do a purchase receipt and a move by hand. Nothing refuses such a line.
- **Fix size:** medium: convert when the unit is a known one, or refuse a unit the product cannot be counted in; because the box is free text ("box") it needs a decision
- **Proof:** RUN.
```rust
async fn t17_two_tonnes_sold_hold_two_thousand_kilograms() -> Result<()> {
    let world = ready().await?;
    receive(&world, "BOLT", "5000", None).await?;
    let id = sell(&world, &[("BOLT", "2", Some("TON"), None)]).await?;
    delivery::reserve_order(&world.handle, &id, DAY).await?;
    let held: Vec<Decimal> = world
        .handle
        .conn()
        .query("SELECT VALUE qty FROM stock_reservation")
        .await?
        .take(0)?;
    assert_eq!(held, vec![d("2000")], "the ledger counts bolts in KG");
    Ok(())
}
```
Failing line(s):
```
the ledger counts bolts in KG   left: [2]   right: [2000]
```
- **Confidence:** medium: the unit may have been meant as words only

### 10. A refused receipt of serials has already received some of them

- **Where:** `src/modules/stock/src/actions/lots.rs:285`
- **What happens:** Three units are received on S-1, S-2 and S-3, and S-3 is already on a shelf. The person is told no, but S-1 and S-2 are in stock. Correcting the third and sending again is refused for S-1.
- **Code:**
```rust
    let each = moving.value.map(|value| value / moving.qty);
    let mut rows = Vec::new();
    for serial in named {
        let lot = find_or_create_lot_on(
            handle,
            NewLot {
```
- **Tried to refute:** Each serial is its own transaction and nothing takes the earlier ones back. `moves_statement` exists to write several moves in one transaction, and pickings and the till use it. The serial tests only refuse a list of one or a wrong count.
- **Fix size:** small to medium: prepare the moves and write them together
- **Proof:** RUN.
```rust
async fn t07_a_refused_receipt_of_serials_receives_nothing() -> Result<()> {
    let world = ready().await?;
    let registry = registry()?;
    registry
        .call(&world.ctx, "stock.keep_by_serial", json!({ "sku": "BOLT", "serials": true }))
        .await?;
    let three = |serials: &str, qty: &str| {
        json!({ "sku": "BOLT", "from": "SUPPLIER", "to": "STOCK", "qty": qty, "serials": serials })
    };
    registry.call(&world.ctx, "stock.receive", three("S-3", "1")).await?;
    let refused = registry
        .call(&world.ctx, "stock.receive", three("S-1\nS-2\nS-3", "3"))
        .await
        .expect_err("S-3 is on the shelf");
    assert_eq!(refused.code, "stock.serial_on_a_shelf");
    assert_eq!(at_place(&world, "BOLT", "STOCK").await?, d("1"), "a refused receipt moved goods");
    Ok(())
}
```
Failing line(s):
```
a refused receipt moved goods   left: 3   right: 1
```
- **Confidence:** high

### 11. Production and made-to-order sales do not work in a second company

- **Where:** `src/modules/stock/src/published/places.rs:151`, `src/modules/stock/src/routes/demand.rs:49`
- **What happens:** (1) A second company with its own warehouse cannot use materials or make goods: it is told there is no production place, although PRODUCTION is one of the six places every company uses. (2) A sale of that company for a product supplied by purchase or manufacture is confirmed and no request is written; nobody is told.
- **Code:**
```rust
    let Some(warehouse) = warehouses::by_code(handle, "ANA").await? else {
        return Ok(());
    };
```
- **Tried to refute:** (1) The filter asks for the company's own place before `PLACE_AND`, which lets the shared ones in, is reached. Opening a warehouse makes no production place, and manufacturing completes through this function. A person can add one by hand, so there is a way round. (2) The confirmation always asks for the warehouse ANA; another company's reads as not there and the function returns success. The Routes screen was taught to use the company's own warehouse (`warehouses::usual`); this was not.
- **Fix size:** small for the place; medium for the sale, which should use a warehouse of the order's company
- **Proof:** RUN.
```rust
async fn tmp_2a_goods_are_made_in_the_second_company() -> Result<()> {
    let (_handle, _first, south, _both) = two_with_shelves().await?;
    let made = published::consume_in_company(
        south.handle(),
        south.actor(),
        serde_json::from_value::<serde_json::Value>(json!({}))
            .map(|_| published::Selling {
                sku: "ACID-1".into(),
                lot: None,
                shelf: "SOUTH-STOCK".into(),
                qty: d("2"),
                reference: "MO-1".into(),
            })
            .expect("goods"),
        "2026-12-01",
        "south",
    )
    .await;
    assert_eq!(made.map(|_| ()).map_err(|err| err.code), Ok(()));
    Ok(())
}

async fn tmp_2a_a_made_to_order_sale_of_the_second_company_is_asked_for() -> Result<()> {
    let (handle, first, south, _both) = two_with_shelves().await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_tax::migrate(&handle).await?;
    xlarge_module_tax::actions::seed(&handle).await?;
    xlarge_module_currency::migrate(&handle).await?;
    xlarge_module_currency::actions::seed(&handle).await?;
    xlarge_module_sales::migrate(&handle).await?;
    xlarge_module_sales::extend(&handle).await?;
    let customer = xlarge_module_partners::actions::create(
        &handle,
        serde_json::from_value(json!({ "name": "Deniz Su", "kind": "customer" }))
            .expect("a partner"),
    )
    .await?
    .id;
    routes::set_supply(&handle, "ACID-1", "purchase").await?;
    let mut asked = Vec::new();
    for who in [&first, &south] {
        let order = order_for(who, &customer, "ACID-1", "3").await?;
        routes::after_confirm(who.handle(), &order.row.id).await?;
        asked.push(routes::procurements_of(&handle, &order.row.id).await?.len());
    }
    assert_eq!(asked, vec![1, 1], "requests of the first company and of the second");
    Ok(())
}
```
Failing line(s):
```
left: Err("stock.no_production_place")   right: Ok(())
requests of the first company and of the second   left: [1, 0]   right: [1, 1]
```
- **Confidence:** high

### 12. A package that cannot be moved is half moved, and then cannot be moved at all

- **Where:** `src/modules/stock/src/packages.rs:574`
- **What happens:** A package holds 10 bolts and 5 nuts, and the nuts were given out meanwhile. Moving it is refused, but the bolts are already on the new shelf while the package still says the old one. Every later try is refused for the bolts.
- **Code:**
```rust
        if !packed.location.eq_ignore_ascii_case(to.trim()) {
            for line in &packed.lines {
                crate::actions::move_stock(
                    handle,
                    by,
                    "transfer",
```
- **Tried to refute:** One transaction for each line and another for the package. Pickings were changed to one transaction for this very reason ("validating again never moves a line twice"). Putting one package in another uses the same function.
- **Fix size:** medium: `prepared` and `moves_statement` as pickings do, the inner packages included
- **Proof:** RUN.
```rust
async fn t10_a_package_that_cannot_move_moves_nothing() -> Result<()> {
    let world = ready().await?;
    rack(&world, "RACK").await?;
    receive(&world, "BOLT", "10", None).await?;
    receive(&world, "NUT", "5", None).await?;
    pack(&world, "P-1", &[("BOLT", "10"), ("NUT", "5")]).await?;
    go(&world, "issue", "NUT", "STOCK", "PRODUCTION", "5", None).await?;
    packages::move_package(&world.handle, &world.keeper, "P-1", "RACK", DAY)
        .await
        .expect_err("the nuts are gone");
    assert_eq!(packages::package(&world.handle, "P-1").await?.location, "STOCK");
    assert_eq!(at_place(&world, "BOLT", "RACK").await?, Decimal::ZERO, "a refused move moved the bolts");
    Ok(())
}
```
Failing line(s):
```
a refused move moved the bolts   left: 10   right: 0
```
- **Confidence:** high; packages have no screen yet, so it is met through the assistant or the API

### 13. Putting a size away stops the orders already taken for it

- **Where:** `src/modules/stock/src/delivery/picking.rs:216`
- **What happens:** A size is archived while a confirmed order for it waits and the goods are on the shelf. The order's delivery card no longer loads, and reserving and shipping are refused, for every line of the order.
- **Code:**
```rust
        let mut needs = state.to_ship;
        let shelf_variant =
            crate::actions::receipt_variant(handle, product, line.variant.as_deref()).await?;
        for found in on_shelves(
```
- **Tried to refute:** `receipt_variant` refuses an archived size, which is right for a receipt. Returns and stocktakes use `return_variant`, whose comment says why: a size archived since is still a shelf with goods on it. `reserving.rs:269` and `shipping.rs:307` have the same call. Archiving does not look at open orders.
- **Fix size:** small: use `return_variant` in the three places
- **Proof:** RUN.
```rust
async fn t23_a_size_put_away_does_not_stop_its_open_order() -> Result<()> {
    let world = ready().await?;
    let (_, size) = sized(&world).await?;
    receive_size(&world, Some(&size), "3", "90").await?;
    let id = sell(&world, &[("BOLT", "2", None, Some(&size))]).await?;
    let row = xlarge_module_products::variants::get_variant(&world.handle, &size).await?;
    xlarge_module_products::variants::archive_variant(&world.handle, &size, row.version).await?;
    let view = delivery::view(&world.handle, &id, DAY).await;
    assert_eq!(view.map(|view| view.shippable).map_err(|err| err.code), Ok(true));
    Ok(())
}
```
Failing line(s):
```
left: Err("stock.variant_archived")   right: Ok(true)
```
- **Confidence:** high

### 14. A made-to-order line added after the order was confirmed is asked for by nobody

- **Where:** `src/modules/stock/src/hooks.rs:63`
- **What happens:** A confirmed order takes another line. If that product is supplied by purchase or manufacture, or shipped by the supplier, no request is written and nothing says so. The line stays to ship for ever.
- **Code:**
```rust
                    crate::delivery::reserve_order(ctx.handle(), &id, &ctx.today().to_string())
                        .await?;
                    Ok(())
                })
```
- **Tried to refute:** The confirmation hook writes the requests and the supplier-to-customer trace; the added-line hook only reserves. Calling the first one again would not help: it stops when the order already has any request.
- **Fix size:** medium: requests kept per line
- **Proof:** RUN.
```rust
async fn t14_a_made_to_order_line_added_after_confirming_is_asked_for() -> Result<()> {
    let world = ready().await?;
    let registry = registry()?;
    receive(&world, "NUT", "5", None).await?;
    routes::set_supply(&world.handle, "BOLT", "purchase").await?;
    let order = draft(&world, &[("NUT", "1", None, None)]).await?;
    registry
        .call(
            &world.ctx,
            "sales.confirm_order",
            json!({ "id": order.row.id, "version": order.row.version }),
        )
        .await?;
    registry
        .call(
            &world.ctx,
            "sales.add_order_line",
            json!({ "id": order.row.id, "product": "BOLT", "qty": "2", "unitPrice": "10", "vatCode": "KDV20" }),
        )
        .await?;
    let asked = routes::procurements_of(&world.handle, &order.row.id).await?;
    assert_eq!(asked.len(), 1, "nothing asks for the bolts");
    Ok(())
}
```
Failing line(s):
```
nothing asks for the bolts   left: 0   right: 1
```
- **Confidence:** high

### 15. Goods sent out by the route are offered for shipping again

- **Where:** `src/modules/stock/src/delivery/reserving.rs:96`
- **What happens:** With delivery in two or three steps, a confirmed order opens its transfers and the last one takes the goods to the customer and tells the books their cost. The order's card still says all is to ship and offers the button; pressing it sends the goods, and posts the cost, a second time. The order can also still be cancelled.
- **Code:**
```rust
            to_ship: if ships {
                (line.qty - shipped).max(Decimal::ZERO)
            } else {
                Decimal::ZERO
            },
```
- **Tried to refute:** What was shipped is counted from delivery notes only, and a transfer writes none and lowers no reservation. The comment in `hooks.rs` says the note is the one-step delivery and the transfers are the route, but nothing hides one when the other is used.
- **Fix size:** large: decide which of the two ships an order, then make the other follow
- **Proof:** RUN.
```rust
async fn t18_goods_shipped_by_their_route_are_not_still_to_ship() -> Result<()> {
    let world = ready().await?;
    routes::set_flow(&world.handle, "ANA", 1, 2, false).await?;
    receive(&world, "BOLT", "10", None).await?;
    let id = sell(&world, &[("BOLT", "4", None, None)]).await?;
    routes::after_confirm(&world.handle, &id).await?;
    for picking in routes::pickings_of(&world.handle, &id).await? {
        routes::validate(&world.handle, &world.keeper, DAY, &picking.id, d("4"), None).await?;
    }
    assert_eq!(at_place(&world, "BOLT", "CUSTOMER").await?, d("4"));
    let view = delivery::view(&world.handle, &id, DAY).await?;
    assert_eq!(view.lines[0].to_ship, Decimal::ZERO, "four went out and four are offered again: shippable {}", view.shippable);
    Ok(())
}
```
Failing line(s):
```
four went out and four are offered again: shippable true   left: 4   right: 0
```
- **Confidence:** high that it happens; medium on reach, since the transfers can be validated only through the assistant or the API

### 16. The pick list offers goods held for another order

- **Where:** `src/modules/stock/src/delivery/picking.rs:228`
- **What happens:** Five are on the shelf and all five are held for the first order. The second order shows 0 reserved, 5 to pick and the Ship button. Shipping it leaves the first order with a reservation and nothing on the shelf.
- **Code:**
```rust
            handle,
            product,
            Some(today),
            shelf_variant.as_deref(),
            &order.company,
            withheld,
```
- **Tried to refute:** The pick list reads what lies on the shelves and never the reservations, and the write does not either. The schema's comment says a hold is there "so the same bottle is not promised twice". No test or comment says that another order may take it.
- **Fix size:** medium: leave out what is held for others, or say on the card whose goods they are
- **Proof:** RUN.
```rust
async fn t27_goods_held_for_one_order_are_not_another_orders_to_ship() -> Result<()> {
    let world = ready().await?;
    receive(&world, "BOLT", "5", None).await?;
    let first = sell(&world, &[("BOLT", "5", None, None)]).await?;
    let second = sell(&world, &[("BOLT", "5", None, None)]).await?;
    let held = delivery::reserve_order(&world.handle, &first, DAY).await?;
    assert_eq!(held.lines[0].reserved, d("5"));
    let other = delivery::reserve_order(&world.handle, &second, DAY).await?;
    assert_eq!(other.lines[0].reserved, Decimal::ZERO);
    assert!(!other.shippable, "all five are held for the first order");
    Ok(())
}
```
Failing line(s):
```
all five are held for the first order
```
- **Confidence:** medium: a judgement about what a reservation promises

### 17. Goods in a transfer on its way are missing from the stock value

- **Where:** `src/modules/stock/src/worth.rs:260`
- **What happens:** All of a product, worth 1000, is sent to another shelf. Until it is received the Stock value screen and the overview say 0, while the books still hold 1000 on 153. A month end with goods on their way is short.
- **Code:**
```rust
            .filter_map(|row| {
                let key = (row.product.clone(), row.company.clone());
                let last = last_by
                    .remove(&key)
                    .filter(|last| last.on_hand_qty > Decimal::ZERO)?;
```
- **Tried to refute:** A transfer posts nothing to the books, on purpose, but the line that leaves the shelf lowers the running value and the line in transit has no cost row. The help says such goods are on no shelf; it does not say they leave the value, and it says a move between two of your own shelves changes nothing.
- **Fix size:** medium: add what is in transit at the cost it left with, or say on the screen how much is on its way
- **Proof:** RUN.
```rust
async fn t25_goods_on_their_way_are_still_ours() -> Result<()> {
    let world = ready().await?;
    rack(&world, "RACK").await?;
    receive(&world, "BOLT", "10", Some("1000")).await?;
    let made = transfers::new_transfer(
        &world.ctx,
        NewTransfer {
            from: "STOCK".into(),
            to: "RACK".into(),
            note: None,
        },
    )
    .await?;
    transfers::add_line(
        &world.ctx,
        NewTransferLine {
            id: made.id.clone(),
            sku: "BOLT".into(),
            lot: None,
            qty: d("10"),
        },
    )
    .await?;
    transfers::send(&world.ctx, &made.id).await?;
    assert_eq!(shelves_value(&world).await?, d("1000"), "nothing left account 153");
    Ok(())
}
```
Failing line(s):
```
nothing left account 153   left: 0   right: 1000
```
- **Confidence:** medium: it may be meant, but then the screen should say it

### 18. Posting freight changes the value of days gone by

- **Where:** `src/modules/stock/src/worth.rs:217`
- **What happens:** Freight is written down on 1 October and posted on the 2nd. The books take it on the 2nd; the Stock value for 1 October rises when it is posted.
- **Code:**
```rust
                    landed.places ?? 2 AS places,
                    time::format(landed.posted_at, '%+') AS posted_at
             FROM stock_landed_cost_line
             WHERE landed.state = 'posted' AND landed.day <= $day
```
- **Tried to refute:** `landed.day` is the day the draft was made (`landed.rs:275`), while the books get the day of posting (`landed.rs:358`). The bill shares beside it use the day the books put them on.
- **Fix size:** small: keep the posting day and read by it
- **Proof:** RUN.
```rust
async fn t24_freight_posted_today_leaves_yesterdays_value_alone() -> Result<()> {
    let world = ready().await?;
    actions::move_stock(
        &world.handle,
        &world.keeper,
        "receipt",
        Moving {
            sku: "BOLT".into(),
            lot: None,
            from: "SUPPLIER".into(),
            to: "STOCK".into(),
            qty: d("10"),
            unit: None,
            value: Some(d("1000")),
            reference: None,
        },
        "2026-08-01",
    )
    .await?;
    let line: Vec<String> = world
        .handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM stock_move WHERE qty > 0dec")
        .await?
        .take(0)?;
    // Kept on the first, posted on the second: the books take it on the second.
    freight(&world, "2026-10-01", 2_000, line).await?;
    let first = chrono::NaiveDate::from_ymd_opt(2026, 10, 1).expect("a day");
    let value = worth::totals(&world.handle, first, world.ctx.timezone()).await?.value;
    assert_eq!(value, d("1000"), "the first of October changed after the fact");
    Ok(())
}
```
Failing line(s):
```
the first of October changed after the fact   left: 1020.00   right: 1000
```
- **Confidence:** high

### 19. Two charges at once put two shipping lines on the order

- **Where:** `src/modules/stock/src/carriers.rs:389`
- **What happens:** Two people press Add the shipping line at the same moment. One is told the order already has a charge, and its shipping line stays on the order all the same: the customer is asked for the freight twice.
- **Code:**
```rust
    let (line, unit_price) = xlarge_module_sales::published::add_priced_line(
        ctx,
        xlarge_module_sales::published::PricedLine {
            order: Some(order.id.clone()),
```
- **Tried to refute:** The check that the order has no charge is a read; the line and the link are two writes after it, in two transactions. The unique index stops the second link, after its line is on the order.
- **Fix size:** small to medium: write the link first, or both in one transaction
- **Proof:** RUN.
```rust
async fn t16_two_charges_at_once_add_one_shipping_line() -> Result<()> {
    let world = ready().await?;
    let carrier = carriers::save(
        &world.handle,
        carriers::Save {
            code: "YK".into(),
            name: "Carrier".into(),
            product: "POST".into(),
        },
    )
    .await?;
    carriers::set_rule(
        &world.handle,
        &carrier.code,
        vec![carriers::Band {
            kind: "fixed".into(),
            from_value: 0,
            fee_kurus: 1500,
        }],
    )
    .await?;
    let post = product_id(&world, "POST").await?;
    xlarge_module_sales::actions::set_price(
        &world.ctx,
        xlarge_module_sales::model::SettingPrice {
            id: format!("product:{post}"),
            version: None,
            price: Some(Some(d("15"))),
            vat: Some(Some("KDV20".into())),
        },
    )
    .await?;
    let order = draft(&world, &[("BOLT", "2", None, None)]).await?;
    let one = || {
        carriers::charge(
            &world.ctx,
            carriers::Charge {
                order: order.row.id.clone(),
                carrier: "YK".into(),
            },
        )
    };
    let (first, second) = tokio::join!(one(), one());
    println!("first {:?} second {:?}", first.as_ref().err(), second.as_ref().err());
    assert!(first.is_ok() || second.is_ok(), "one is charged");
    let now = orders::get(&world.handle, &order.row.id).await?;
    let lines = now
        .lines
        .iter()
        .filter(|line| line.row.product.as_deref() == Some("POST"))
        .count();
    assert_eq!(lines, 1, "the refused charge left its line on the order");
    Ok(())
}
```
Failing line(s):
```
first Some(AppError { code: "db.duplicate", params: {"index": "stock_order_shipping_order"}, field: None, status: 409 }) second None
the refused charge left its line on the order   left: 2   right: 1
```
- **Confidence:** high that it happens; it needs two at once

### 20. The steps form switches the quality check off

- **Where:** `src/modules/stock/src/routes/actions.rs:171`
- **What happens:** A warehouse receives in two steps with a quality check. Somebody changes the delivery steps in the form on the Routes screen, and the quality step is gone. The form has no box for it and does not say so. It also always starts at 1 and 1 for ANA, not at what the warehouse has.
- **Code:**
```rust
    #[serde(deserialize_with = "xlarge_platform::wire::whole")]
    delivery_steps: i64,
    #[serde(default)]
    quality_on_receipt: bool,
}
```
- **Tried to refute:** `surfaces/routes.toml` has the warehouse and the two step boxes only; a field left out reads as false and is written.
- **Fix size:** small: add the box, and keep what is stored when the field is absent
- **Proof:** RUN.
```rust
async fn t21_the_steps_form_keeps_the_quality_check() -> Result<()> {
    let world = ready().await?;
    routes::set_flow(&world.handle, "ANA", 2, 1, true).await?;
    // What the form on the routes screen sends: it has no box for it.
    let after = registry()?
        .call(
            &world.ctx,
            "stock.set_warehouse_flow",
            json!({ "code": "ANA", "receiptSteps": "2", "deliverySteps": "2" }),
        )
        .await?;
    assert_eq!(after["qualityOnReceipt"], true, "{after}");
    Ok(())
}
```
Failing line(s):
```
{"code":"ANA",...,"receiptSteps":2,"deliverySteps":2,"qualityOnReceipt":false,...}   left: Bool(false)   right: true
```
- **Confidence:** high; receipts do not walk these steps yet, so today it only loses the setting

### 21. The product's stock card overwrites a colleague's change without a word

- **Where:** `src/modules/stock/src/levels.rs:245`
- **What happens:** Two people have the card open. One sets the reorder point to 5, the other, still seeing the old value, sets 9. The first is lost and nobody is told.
- **Code:**
```rust
    pub id: String,
    #[serde(default)]
    pub version: Option<i64>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::mentioned")]
    pub reorder_point: Option<Option<Decimal>>,
```
- **Tried to refute:** The card sends the version it read and `set_item` takes it and never looks at it; it only adds one to it. The module contract and this README say an update carries the version it read (`stock.stale`). Only the field sent is written, so a change to another field is safe.
- **Fix size:** small: compare in the write; a caller that sends no version keeps working
- **Proof:** RUN.
```rust
async fn t13_a_card_read_before_a_colleagues_change_is_stale() -> Result<()> {
    let world = ready().await?;
    let id = product_id(&world, "BOLT").await?;
    let registry = registry()?;
    registry
        .call(&world.ctx, "stock.set_product_stock", json!({ "id": id, "version": 0, "reorderPoint": "5" }))
        .await?;
    let second = registry
        .call(&world.ctx, "stock.set_product_stock", json!({ "id": id, "version": 0, "reorderPoint": "9" }))
        .await;
    assert!(second.is_err(), "the second write read version 0 and overwrote the first");
    Ok(())
}
```
Failing line(s):
```
the second write read version 0 and overwrote the first
```
- **Confidence:** high

### 22. A cancelled order's open request can still be handed on

- **Where:** `src/modules/stock/src/hooks.rs:101`
- **What happens:** An order for a made-to-order product is cancelled. Its request, if it was still open (no bill or more than one, no single supplier), stays on the Requests screen with its button, and pressing it buys or makes goods for an order that is gone. Transfers of a stepped delivery stay as drafts in the same way (read only).
- **Code:**
```rust
                Box::pin(async move {
                    let id = input["id"].as_str().unwrap_or_default().to_string();
                    crate::delivery::release_order(ctx.handle(), &id).await
                })
```
- **Tried to refute:** The cancel hook only sets reservations to nought. The schema has a `cancelled` state for both; no code writes it. The hand-on asks only whether the request is open.
- **Fix size:** small: cancel open requests and draft transfers in the same hook
- **Proof:** RUN.
```rust
async fn t15_a_cancelled_order_asks_for_nothing() -> Result<()> {
    let world = ready().await?;
    let registry = registry()?;
    routes::set_supply(&world.handle, "BOLT", "manufacture").await?;
    let order = draft(&world, &[("BOLT", "2", None, None)]).await?;
    registry
        .call(
            &world.ctx,
            "sales.confirm_order",
            json!({ "id": order.row.id, "version": order.row.version }),
        )
        .await?;
    let now = orders::get(&world.handle, &order.row.id).await?;
    registry
        .call(
            &world.ctx,
            "sales.cancel_order",
            json!({ "id": order.row.id, "version": now.row.version }),
        )
        .await?;
    let asked = routes::procurements_of(&world.handle, &order.row.id).await?;
    assert_eq!(asked.len(), 1);
    assert_ne!(asked[0].state, "open", "a cancelled order still asks for goods");
    Ok(())
}
```
Failing line(s):
```
a cancelled order still asks for goods   left: "open"   right: "open"
```
- **Confidence:** high; a request that was handed on at once is not affected

### 23. Smaller: the low-stock bell stays silent after a reorder point was removed and set again

- **Where:** `src/modules/stock/src/levels.rs:433`
- **What happens:** A product falls below its point and the bell rings. The point is taken away, and later a new one is set and the product is below it: no bell, because the first fall was never closed.
- **Code:**
```rust
        if !level.low {
            if level.reorder_point.is_some() {
                handle
                    .guarded(
                        "UPDATE type::record('stock_item', $product) SET low_since = NONE
                             WHERE low_since != NONE;",
```
- **Tried to refute:** The day of the fall is cleared only for a product that has a point and is above it, and the bell rings once for each such day.
- **Fix size:** small
- **Proof:** RUN.
```rust
async fn t20_a_reorder_point_taken_away_ends_the_fall() -> Result<()> {
    let world = ready().await?;
    let id = product_id(&world, "BOLT").await?;
    receive(&world, "BOLT", "4", None).await?;
    let registry = registry()?;
    let set = |point: serde_json::Value| json!({ "id": id, "reorderPoint": point });
    registry.call(&world.ctx, "stock.set_product_stock", set(json!("5"))).await?;
    levels::tell_low(&world.handle, "2026-10-02").await?;
    registry.call(&world.ctx, "stock.set_product_stock", set(json!(null))).await?;
    levels::tell_low(&world.handle, "2026-10-03").await?;
    let since: Vec<Option<String>> = world
        .handle
        .conn()
        .query("SELECT VALUE low_since ?? NONE FROM stock_item")
        .await?
        .take(0)?;
    assert_eq!(since, vec![None], "the next fall will not ring");
    Ok(())
}
```
Failing line(s):
```
the next fall will not ring   left: [Some("2026-10-02")]   right: [None]
```
- **Confidence:** high

### 24. Smaller: one transfer named twice doubles the pick list; the same goods go into two packages

- **Where:** `src/modules/stock/src/picking_batch.rs:260`, `src/modules/stock/src/packages.rs:301`
- **What happens:** A pick list opened with the same transfer twice asks for 4 where 2 are wanted. Ten bolts on a shelf can be packed into two packages of ten; the second can then never be moved.
- **Code:**
```rust
        let there = held(handle, &product.id, place, lot_id.as_deref()).await?;
        if there < line.qty {
            return Err(AppError::new("stock.package_short").on_field("qty"));
        }
```
- **Tried to refute:** A landed cost refuses the same line twice; the pick list does not, and it only looks at other lists. Packing looks at the shelf and not at what is already packed there.
- **Fix size:** small
- **Proof:** RUN.
```rust
async fn t22_one_transfer_named_twice_is_listed_once() -> Result<()> {
    let world = ready().await?;
    let picking =
        routes::open_picking(&world.handle, "SO-1", "pick", "STOCK", "CUSTOMER", "BOLT", d("2"))
            .await?;
    let opened = picking_batch::open(
        &world.ctx,
        Opening {
            kind: "wave".into(),
            pickings: vec![picking.id.clone(), picking.id],
            responsible: world.keeper.clone(),
        },
    )
    .await;
    if let Ok(batch) = opened {
        assert_eq!(batch.lines[0].qty, d("2"), "the transfer asks for two");
    }
    Ok(())
}

async fn t11_goods_already_in_a_package_are_not_packed_again() -> Result<()> {
    let world = ready().await?;
    receive(&world, "BOLT", "10", None).await?;
    pack(&world, "P-1", &[("BOLT", "10")]).await?;
    let again = pack(&world, "P-2", &[("BOLT", "10")]).await;
    assert!(again.is_err(), "ten bolts are in two packages of ten");
    Ok(())
}
```
Failing line(s):
```
the transfer asks for two   left: 4   right: 2
ten bolts are in two packages of ten
```
- **Confidence:** high that it happens; both are reached only through the assistant or the API

### 25. Smaller: shipping one line wants the batch code in its exact capitals

- **Where:** `src/modules/stock/src/delivery/shipping.rs:318`
- **What happens:** Batch L-1 typed as l-1 is refused as not on that shelf when one line is shipped by hand. Receiving and issuing take either.
- **Code:**
```rust
    .await?
    .into_iter()
    .find(|shelf| shelf.place.eq_ignore_ascii_case(&from) && shelf.lot.as_deref() == lot)
    .ok_or_else(|| AppError::not_found("stock.not_on_that_shelf").on_field("from"))?;
```
- **Tried to refute:** Every other door finds a batch by its folded key, and the README says any case. The place is compared with ASCII rules only, so a Turkish place code would miss too.
- **Fix size:** small
- **Proof:** RUN.
```rust
async fn t26_a_batch_is_named_in_any_case_when_a_line_is_shipped() -> Result<()> {
    let world = ready().await?;
    registry()?
        .call(&world.ctx, "stock.keep_in_batches", json!({ "sku": "BOLT", "batches": true }))
        .await?;
    actions::find_or_create_lot(
        &world.handle,
        serde_json::from_value(json!({ "sku": "BOLT", "code": "L-1" })).expect("a lot"),
    )
    .await?;
    actions::move_stock(
        &world.handle,
        &world.keeper,
        "receipt",
        serde_json::from_value(
            json!({ "sku": "BOLT", "lot": "l-1", "from": "SUPPLIER", "to": "STOCK", "qty": "5" }),
        )
        .expect("a move"),
        DAY,
    )
    .await?;
    let id = sell(&world, &[("BOLT", "2", None, None)]).await?;
    let order = orders::get(&world.handle, &id).await?;
    let shipped = delivery::ship_line(
        &world.ctx,
        delivery::ShipLine {
            line: order.lines[0].row.id.clone(),
            lot: Some("l-1".into()),
            from: "stock".into(),
            qty: d("2"),
        },
    )
    .await;
    assert_eq!(shipped.map(|_| ()).map_err(|err| err.code), Ok(()));
    Ok(())
}
```
Failing line(s):
```
left: Err("stock.not_on_that_shelf")   right: Ok(())
```
- **Confidence:** high; reached through the assistant or the API

### 26. Smaller: one request handed on twice at once buys twice

- **Where:** `src/modules/stock/src/fulfil.rs:123`
- **What happens:** Two people press the button on one open request together. Both see it open, both raise a purchase request or a manufacturing order, and only then is it marked done.
- **Code:**
```rust
    let row = crate::routes::procurement_of(ctx.handle(), id).await?;
    if row.state != "open" {
        return Err(AppError::new("stock.procurement_already_done").on_field("state"));
    }
    let answered = port
        .fulfil(ctx, &row.kind, &row.product, row.qty, &row.origin)
```
- **Tried to refute:** Neither purchase nor manufacturing looks for an earlier one with the same origin in the path the host wires.
- **Fix size:** small to medium: claim the request first, give it back if nobody takes it
- **Proof:** read only, no test was run: the wired answer lives in the server crate, which was not built for this.
- **Confidence:** medium

## Findings: bank, departments, helpdesk, lunch, meetings, project, stats

### 27. Hours billed from an order line lose the order's currency and the line's discount

- **Where:** `src/modules/project/src/work/billing.rs:307`

- **What happens:** A project opened by a confirmed sales order line bills its hours on a draft invoice at that line's price. Only the bare unit price is carried over. An order in euro at 100 an hour becomes a draft in the workspace's currency at 100 an hour. A line sold with 10 per cent off is billed at the full price. The project's Invoiced and Profit figures use the same bare price.

- **Code:**

```
                    description: format!("{} ({})", line.task_name, line.day),
                    qty: line.hours,
                    unit_price: price.unit_price,
                    discount: None,
                    loyalty_discount: 0,
```

- **Tried to refute:** `line_price` in `src/modules/sales/src/published.rs:310` selects only `description, unit_price, vat_code`, and `write_draft` in `src/modules/invoice/src/published.rs:349` always passes `currency: None`, so nothing later restores either. `invoice.from_order` does carry both. The help says entries are billed "at the price on the order". Limit: no screen marks an order line to open a project today; it is reached through the API (`project.arm_sale_line`).

- **Fix size:** medium: carry the discount and the order's currency through `line_price` and `DraftInvoice`, and use them in the project's figures.

- **Proof:** RUN. In `src/modules/project/tests/billing.rs`, using the helpers of that file:

```rust
/// A service line of a confirmed order in `currency`, with `discount` per
/// cent off, three hours logged on its project and billed: the order, its
/// line and the draft invoice.
async fn proof_billed(
    world: &World,
    currency: &str,
    discount: &str,
) -> Result<(String, xlarge_module_invoice::model::Invoice)> {
    let order = xlarge_module_sales::orders::create(
        &world.ctx,
        serde_json::from_value(serde_json::json!({
            "partner": world.customer, "currency": currency
        }))
        .expect("an order"),
    )
    .await?;
    xlarge_module_sales::orders::add_line(
        &world.ctx,
        serde_json::from_value(serde_json::json!({
            "id": order.row.id, "product": "VISIT", "description": "Sampling visit",
            "qty": "3", "unitPrice": "100", "discount": discount, "vatCode": "KDV20"
        }))
        .expect("a line"),
    )
    .await?;
    let order = xlarge_module_sales::orders::get(&world.handle, &order.row.id).await?;
    let service = order.lines[0].row.id.clone();
    work::arm(&world.ctx, &service).await?;
    let order = xlarge_module_sales::orders::get(&world.handle, &order.row.id).await?;
    xlarge_module_sales::orders::confirm(
        &world.ctx,
        xlarge_module_sales::model::At {
            id: order.row.id.clone(),
            version: order.row.version,
        },
    )
    .await?;
    work::open_armed(&world.ctx, &order.row.id).await?;
    let project = ids(
        world,
        "SELECT VALUE record::id(id) FROM project WHERE sale_line = $line",
        "line",
        &service,
    )
    .await?;
    let task = ids(
        world,
        "SELECT VALUE record::id(id) FROM project_task WHERE sale_line = $line",
        "line",
        &service,
    )
    .await?;
    work::log(
        &world.ctx,
        serde_json::from_value(serde_json::json!({ "task": task[0], "hours": "3" }))
            .expect("hours"),
    )
    .await?;
    let card = work::project(&world.ctx, &project[0]).await?;
    let billed = work::bill(
        &world.ctx,
        Billing {
            id: project[0].clone(),
            version: card.row.version,
            until: None,
        },
    )
    .await?;
    let invoice = billed.invoice.expect("a draft invoice");
    Ok((
        order.row.id,
        xlarge_module_invoice::invoices::get(&world.handle, &invoice).await?,
    ))
}

#[tokio::test]
async fn proof_hours_keep_the_discount_of_the_line_they_are_billed_at() -> Result<()> {
    let world = ready().await?;
    let (_, invoice) = proof_billed(&world, "TRY", "10").await?;
    assert_eq!(invoice.lines[0].row.unit_price, d("100"));
    assert_eq!(invoice.lines[0].row.discount, d("10"));
    Ok(())
}

#[tokio::test]
async fn proof_hours_keep_the_currency_of_the_order_they_are_billed_at() -> Result<()> {
    let world = ready().await?;
    let (_, invoice) = proof_billed(&world, "EUR", "0").await?;
    assert_eq!(invoice.lines[0].row.unit_price, d("100"));
    assert_eq!(invoice.row.currency, "EUR");
    Ok(())
}
```

Fails now with:

```
src/modules/project/tests/billing.rs:624:5: assertion `left == right` failed
  left: 0
 right: 10
src/modules/project/tests/billing.rs:633:5: assertion `left == right` failed
  left: "TRY"
 right: "EUR"
```

- **Confidence:** high

### 28. A bank account cannot be changed or archived from its screen

- **Where:** `src/modules/bank/surfaces/account.toml:27`, `src/modules/bank/src/model.rs:103`

- **What happens:** The account's screen corrects one value at a time and sends only that value with the id and the version. The action needs name, bank and ledger account together. Every correction (name, bank, ledger account, archived) is refused as bad input.

- **Code:**

```
    pub version: i64,
    pub name: String,
    pub bank: String,
    pub ledger_account: String,
    #[serde(default)]
    pub archived: bool,
```

- **Tried to refute:** The client sends `{ id, version, [field]: value }` (`src/apps/web/src/components/detail.tsx:432`) and no server step was found that fills in the rest. The module's README says these three can change on the detail screen. The existing tests call the function with all fields filled, and the browser test of the module never edits an account. Other modules' change types make these fields optional.

- **Fix size:** small: make the fields optional and keep what was not sent.

- **Proof:** RUN. In `src/modules/bank/tests/rules.rs`, using the helpers of that file:

```rust
/// The account's screen corrects one value at a time, and sends that one.
#[tokio::test]
async fn proof_an_account_is_renamed_where_it_is_read() -> Result<()> {
    let world = ready().await?;
    let change = xlarge_module_bank::actions::definitions()
        .into_iter()
        .find(|action| action.name == "bank.change_account")
        .expect("the action");
    (change.handler)(
        world.ctx.clone(),
        json!({ "id": world.account, "version": 1, "name": "Payroll" }),
    )
    .await?;
    let found = banking::account(&world.handle, &world.account).await?;
    assert_eq!((found.name.as_str(), found.bank.as_str()), ("Payroll", "Ziraat"));
    Ok(())
}
```

Fails now with:

```
Error: AppError { code: "action.bad_input", params: {}, field: Some("bank"), status: 400 }
```

- **Confidence:** high

### 29. A statement file with two accounts is loaded wholly onto one

- **Where:** `src/modules/bank/src/statement.rs:481` and `:400`

- **What happens:** An MT940 or CAMT.053 file can hold statements of several accounts. Only the first account number is compared with the chosen account; the lines of all statements are then recorded on it. The other account's money can be matched to invoices from the wrong account.

- **Code:**

```
    let iban = fields
        .iter()
        .find(|(tag, _)| tag == "25")
        .and_then(|(_, value)| {
```

- **Tried to refute:** `import` checks only the one IBAN the parser returns. The MT940 balance check works page by page and refuses a wrong sum, not another account. The function's own comment says nothing is written "when the file names a different account".

- **Fix size:** medium: keep the account with each statement; refuse the file, or take only the chosen account's part and say so.

- **Proof:** RUN. In `src/modules/bank/tests/statement.rs`, using the helpers of that file:

```rust
#[tokio::test]
async fn proof_a_file_of_two_accounts_is_not_put_on_one() -> Result<()> {
    let world = ready().await?;
    let two = format!(
        "{}-\n:20:SECOND\n:25:DE89370400440532013000\n{}",
        file(&[entry("261101", "C100,00NTRFA1", "ours")]),
        entry("261101", "C250,00NTRFB1", "another account's"),
    );
    let loaded = mt940(&world, &two).await;
    let taken = loaded.map(|found| found.added).unwrap_or(0);
    assert!(taken < 2, "{taken} lines landed on one account");
    Ok(())
}

#[tokio::test]
async fn proof_a_camt_file_of_two_accounts_is_not_put_on_one() -> Result<()> {
    let world = ready().await?;
    let part = |iban: &str, amount: &str| {
        format!(
            "<Stmt><Acct><Id><IBAN>{iban}</IBAN></Id></Acct><Ntry><Amt>{amount}</Amt>\
             <CdtDbtInd>CRDT</CdtDbtInd><BookgDt><Dt>2026-11-01</Dt></BookgDt></Ntry></Stmt>"
        )
    };
    let text = format!(
        "<Document>{}{}</Document>",
        part(IBAN, "100"),
        part("DE89370400440532013000", "250")
    );
    let loaded = statement::import(&world.ctx, "Main", "camt.053", &text).await;
    let taken = loaded.map(|found| found.added).unwrap_or(0);
    assert!(taken < 2, "{taken} lines landed on one account");
    Ok(())
}
```

Fails now with:

```
src/modules/bank/tests/statement.rs:687:5: 2 lines landed on one account
src/modules/bank/tests/statement.rs:707:5: 2 lines landed on one account
```

- **Confidence:** high

### 30. A project's cost, invoiced and profit figures are shown a hundred times too large

- **Where:** `src/modules/project/surfaces/project.toml:119`, `:129`, `:139`, `src/modules/project/surfaces/task.toml:38`

- **What happens:** These three figures, and the cost on a task's screen, are whole minor units: 15000 for 150.00 lira. The screens draw them with `money`, which takes major units, so 150.00 is shown as 15,000.00. In a three-place currency it is a thousand times.

- **Code:**

```
label = "project.metric.cost"
value = "/project/costKurus"
format = "money"
```

- **Tried to refute:** `money` in `src/apps/web/src/workspace.ts:233` prints the value as it is. The catalog has `kurus` for whole minor units (`src/catalog/src/lib.rs:385`) and loyalty's screens use it. The module's own billing test shows the values are minor units (three hours at fifty lira is 15 000). No browser test looks at these figures.

- **Fix size:** small: four formats become `kurus`.

- **Proof:** RUN. In `src/modules/project/tests/billing.rs`, using the helpers of that file:

```rust
#[test]
fn proof_cost_in_minor_units_is_drawn_as_one() {
    let screen = xlarge_catalog::SurfaceDef::parse(include_str!("../surfaces/project.toml"))
        .expect("a screen");
    for id in ["cost_metric", "invoiced_metric", "profit_metric"] {
        let metric = screen
            .components
            .iter()
            .find(|c| c.id == id)
            .expect("the metric");
        assert_eq!(
            serde_json::json!(&metric.properties)["format"],
            "kurus",
            "{id}"
        );
    }
}
```

Fails now with:

```
src/modules/project/tests/billing.rs:662:9: assertion `left == right` failed: cost_metric
  left: String("money")
 right: "kurus"
```

- **Confidence:** high

### 31. An imported calendar file with a time zone lands at the wrong hour

- **Where:** `src/modules/meetings/src/calendar/ics.rs:123`

- **What happens:** `DTSTART;TZID=Europe/Istanbul:20261020T093000` is how most calendar programs write a time. The zone is dropped and the time is taken as UTC, so 09:30 is kept as 12:30 local time. A time with no zone at all is treated the same way. Nothing is said.

- **Code:**

```
    let basic = text.strip_suffix('Z').unwrap_or(text);
    NaiveDateTime::parse_from_str(basic, "%Y%m%dT%H%M%S")
        .ok()
        .map(|at| at.and_utc())
```

- **Tried to refute:** The caller cuts the property name at the first `;` and passes only the value, so the zone never reaches this function. The workspace's own time zone is not used either. Existing import tests only use times ending in `Z`.

- **Fix size:** medium: read `TZID`, take a time without a zone in the workspace's zone, and refuse an unknown zone.

- **Proof:** RUN. In `src/modules/meetings/tests/calendar.rs`, using the helpers of that file:

```rust
fn proof_file(events: &str) -> IcsFile {
    IcsFile {
        text: format!("BEGIN:VCALENDAR\r\n{events}END:VCALENDAR\r\n"),
    }
}

#[tokio::test]
async fn proof_a_zoned_time_is_read_in_its_zone() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace_in(&db, "Europe/Istanbul").await?;
    let owner = signed_in(&db, &handle, "ada@example.com", Role::Owner).await?;
    calendar::import_ics(
        &owner,
        proof_file(
            "BEGIN:VEVENT\r\nSUMMARY:Planning\r\n\
             DTSTART;TZID=Europe/Istanbul:20261020T093000\r\n\
             DTEND;TZID=Europe/Istanbul:20261020T103000\r\nEND:VEVENT\r\n",
        ),
    )
    .await?;
    let shown = calendar::events(
        &owner,
        Window {
            from: "2026-10-20".into(),
            to: "2026-10-20".into(),
        },
    )
    .await?;
    let at = chrono::DateTime::parse_from_rfc3339(&shown[0].starts_at).expect("an instant");
    assert_eq!(at.timestamp(), 1_792_477_800, "starts at {}", shown[0].starts_at);
    Ok(())
}
```

Fails now with:

```
src/modules/meetings/tests/calendar.rs:694:5: assertion `left == right` failed: starts at 2026-10-20T09:30:00+00:00
  left: 1792488600
 right: 1792477800
```

- **Confidence:** high

### 32. The next occurrence of a repeating task goes back to the person it was taken from

- **Where:** `src/modules/project/src/plan.rs:521`

- **What happens:** Changing a task's assignee on its screen adds the new person to the list of assignees but leaves the old one, both at place 0. Emptying the assignee leaves the old one too. When the task is done, the next occurrence takes the first of that list: the former assignee.

- **Code:**

```
                 CREATE project_task_assignee SET
                     company = type::record('company', $company),
                     task = type::record('project_task', $task),
                     person = type::record('app_user', $person),
                     place = 0;
             };",
```

- **Tried to refute:** `spawn_next` (`src/modules/project/src/slice/recurrences.rs:215`) reads the assignee from the list, not from the task just finished. `project.set_assignees` does replace the list, but the task's screen uses `project.update_task`. With two rows at the same place, which one comes first is not decided; the emptied case fails every time. Setting a repeat has no form today (API only); the help describes repeating tasks.

- **Fix size:** small: in `update_task`, make the list agree with the assignee in the same write.

- **Proof:** RUN. In `src/modules/project/tests/slice.rs`, using the helpers of that file:

```rust
async fn proof_next_of(
    owner: &Ctx,
    given_to: Option<&str>,
) -> Result<(Option<String>, Option<String>)> {
    let site = project(owner, "Website").await?;
    let first = work::add_task(
        owner,
        serde_json::from_value(serde_json::json!({
            "id": site.id, "name": "Standup", "assignee": "owner@example.com",
            "deadline": "2026-10-13",
        }))
        .expect("a task"),
    )
    .await?;
    slice::set_recurrence(
        owner,
        SetRecurrence {
            task: first.id.clone(),
            every: "week".into(),
            step: 1,
            until: None,
        },
    )
    .await?;
    let changed = work::update_task(
        owner,
        serde_json::from_value(serde_json::json!({
            "id": first.id, "version": first.version, "assignee": given_to,
        }))
        .expect("a change"),
    )
    .await?;
    let done = finish(owner, &changed.id, changed.version).await?;
    let next = work::project(owner, &site.id)
        .await?
        .all
        .into_iter()
        .find(|task| task.row.state != "done")
        .expect("the next one");
    Ok((done.assignee, next.row.assignee))
}

#[tokio::test]
async fn proof_the_next_occurrence_goes_to_nobody_once_nobody_has_it() -> Result<()> {
    let (_handle, owner) = ready().await?;
    let (done, next) = proof_next_of(&owner, None).await?;
    assert_eq!(done, None);
    assert_eq!(next, None);
    Ok(())
}

#[tokio::test]
async fn proof_the_next_occurrence_goes_to_whoever_has_it_now() -> Result<()> {
    let (handle, owner) = ready().await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "clerk@example.com".into(),
            name: "clerk".into(),
            role: Role::Operator,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    // The two rows share a place, so which comes first is chance: several.
    for _ in 0..8 {
        let (done, next) = proof_next_of(&owner, Some("clerk@example.com")).await?;
        assert_eq!(done.as_deref(), Some("clerk@example.com"));
        assert_eq!(next.as_deref(), Some("clerk@example.com"));
    }
    Ok(())
}
```

Fails now with:

```
src/modules/project/tests/slice.rs:728:5: assertion `left == right` failed
  left: Some("owner@example.com")
 right: None
src/modules/project/tests/slice.rs:749:9: assertion `left == right` failed
  left: Some("owner@example.com")
 right: Some("clerk@example.com")
```

- **Confidence:** high

### 33. A decimal comma in capability readings is taken as a subgroup

- **Where:** `src/modules/stats/src/caps.rs:153`

- **What happens:** The screen and the help ask for one value per line. A reading typed as `9,98` is kept as the value 9 in subgroup 98. The mean and Cpk are then wrong, and readings cannot be corrected afterwards.

- **Code:**

```
        let bits: Vec<&str> = line.split(',').map(str::trim).collect();
        if bits.is_empty() || bits.len() > 2 || bits.iter().any(|bit| bit.is_empty()) {
            return Err(bad_line());
        }
        let value: Decimal = bits[0].parse().map_err(|_| bad_line())?;
        let subgroup = if bits.len() == 2 {
```

- **Tried to refute:** The subgroup after a comma is meant, but only a comment in the source says so; the screen and the help (`src/modules/stats/help/studies.en.md:14`) do not. The gauge and experiment grids refuse a line with the wrong number of parts; this one cannot tell. The answer to four readings near 10 was a mean of 9.5000.

- **Fix size:** small to medium: use another mark for the subgroup, or refuse a line that can be read two ways.

- **Proof:** RUN. In `src/modules/stats/tests/it.rs`, using the helpers of that file:

```rust
#[tokio::test]
async fn proof_a_decimal_comma_is_not_a_subgroup() -> Result<()> {
    let world = ready().await?;
    let opened = ask(
        &world.owner,
        "stats.open_capability",
        json!({
            "name": "Shaft", "characteristic": "Diameter", "lsl": "9", "usl": "11",
            "grid": "9,98\n10,02\n10,01\n9,99",
        }),
    )
    .await;
    if let Ok(study) = opened {
        let readings = &study["readings"];
        assert_eq!(readings[0]["value"], "9.98", "{study}");
    }
    Ok(())
}
```

Fails now with:

```
src/modules/stats/tests/it.rs:366:9: assertion `left == right` failed
  left: String("9")
 right: "9.98"
```

- **Confidence:** high

### 34. A calendar file refused halfway leaves its first events behind

- **Where:** `src/modules/meetings/src/calendar/ics.rs:219`

- **What happens:** Events are written one by one. If a later one is refused, for example because an invited address has no account, the person sees a refusal but the earlier events are kept. Importing the corrected file adds them a second time.

- **Code:**

```
    for event in parsed {
        items.push(
            write_event(
                ctx,
                &title_of(&event.summary)?,
                event.start,
```

- **Tried to refute:** Each event is its own write and nothing removes the earlier ones on failure. Nothing recognises an event already imported.

- **Fix size:** medium: check every event first, or write them all in one transaction.

- **Proof:** RUN. In `src/modules/meetings/tests/calendar.rs`, using the helpers of that file:

```rust
#[tokio::test]
async fn proof_a_refused_file_leaves_nothing_behind() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db).await?;
    let owner = signed_in(&db, &handle, "ada@example.com", Role::Owner).await?;
    let refused = calendar::import_ics(
        &owner,
        proof_file(
            "BEGIN:VEVENT\r\nSUMMARY:One\r\nDTSTART:20261102T090000Z\r\nDTEND:20261102T100000Z\r\n\
             END:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Two\r\nDTSTART:20261103T090000Z\r\n\
             DTEND:20261103T100000Z\r\nATTENDEE:mailto:nobody@example.com\r\nEND:VEVENT\r\n",
        ),
    )
    .await;
    assert!(refused.is_err());
    let kept = calendar::events(
        &owner,
        Window {
            from: "2026-11-01".into(),
            to: "2026-11-05".into(),
        },
    )
    .await?;
    assert_eq!(kept.len(), 0, "events kept from a refused file");
    Ok(())
}
```

Fails now with:

```
src/modules/meetings/tests/calendar.rs:714:5: assertion `left == right` failed: events kept from a refused file
  left: 1
 right: 0
```

- **Confidence:** high

### 35. An emptied box says saved and keeps the old value: article category, planned hours

- **Where:** `src/modules/helpdesk/src/desk.rs:984`, `src/modules/project/src/work/tasks.rs:192`

- **What happens:** The screen sends null when a box is emptied, which is meant to clear the value. For an article's category (and text and tags) and for a task's planned hours the null is read as "not sent". The answer is success and the old value stays.

- **Code:**

```
                    "LET $done = (UPDATE type::record('kb_article', $id)
                         SET title = $title ?? title, category = $category ?? category,
                             tags = $tags ?? tags, body = $body ?? body, version = version + 1
```

- **Tried to refute:** The client comment is "An emptied box clears the value (contract rule 17)" (`src/apps/web/src/components/detail.tsx:431`). Neither field is marked required on its screen. Other fields of the same project type use the helper that tells null from absent; these do not.

- **Fix size:** small: read these fields with the same helper and clear on null.

- **Proof:** RUN. In `src/modules/helpdesk/tests/rules.rs`, using the helpers of that file:

```rust
async fn proof_call(ctx: &Ctx, name: &str, input: serde_json::Value) -> Result<serde_json::Value> {
    let action = xlarge_module_helpdesk::actions::definitions()
        .into_iter()
        .find(|action| action.name == name)
        .expect("the action");
    (action.handler)(ctx.clone(), input).await
}

/// The article's screen sends null for a box somebody emptied.
#[tokio::test]
async fn proof_an_article_s_category_can_be_emptied() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let made = proof_call(
        &mia,
        "helpdesk.write_article",
        serde_json::json!({ "title": "Pumps", "category": "Hardware", "body": "Text" }),
    )
    .await?;
    let after = proof_call(
        &mia,
        "helpdesk.write_article",
        serde_json::json!({ "id": made["id"], "version": made["version"], "category": null }),
    )
    .await?;
    assert!(after["category"].is_null(), "still {}", after["category"]);
    Ok(())
}
```

In `src/modules/project/tests/slice.rs`, using the helpers of that file:

```rust
/// The task's screen sends null for a box somebody emptied.
#[tokio::test]
async fn proof_planned_hours_can_be_emptied() -> Result<()> {
    let (_handle, owner) = ready().await?;
    let site = project(&owner, "Website").await?;
    let first = work::add_task(
        &owner,
        serde_json::from_value(serde_json::json!({
            "id": site.id, "name": "Design", "plannedHours": "8",
        }))
        .expect("a task"),
    )
    .await?;
    let after = work::update_task(
        &owner,
        serde_json::from_value(serde_json::json!({
            "id": first.id, "version": first.version, "plannedHours": null,
        }))
        .expect("a change"),
    )
    .await?;
    assert_eq!(after.planned_hours, Decimal::ZERO);
    Ok(())
}
```

Fails now with:

```
src/modules/helpdesk/tests/rules.rs:901:5: still "Hardware"
src/modules/project/tests/slice.rs:775:5: assertion `left == right` failed
  left: 8
 right: 0
```

- **Confidence:** high

### 36. A guest whose account was closed cannot be taken off a meeting

- **Where:** `src/modules/meetings/src/register.rs:531`

- **What happens:** The meeting offers the guest under "Take off the list", but the press is refused with "no such person", because the shared lookup refuses a closed account.

- **Code:**

```
    let whom = person(ctx, &input.person, "person").await?;
    if !may_remove(&was, &whom) {
        return Err(AppError::new("meetings.organiser_attends").on_field("person"));
    }
```

- **Tried to refute:** The choice list (`src/modules/meetings/src/register.rs:160`) filters on the address and the organiser only, so the closed account is offered. The lookup's comment explains why a closed account may not be invited; removing one is the opposite case.

- **Fix size:** small: look the person up among the meeting's own guests.

- **Proof:** RUN. In `src/modules/meetings/tests/rules.rs`, using the helpers of that file:

```rust
#[tokio::test]
async fn proof_a_guest_whose_account_closed_can_be_taken_off() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    signed_in(&db, &handle, "acme", "ada@example.com", Role::Staff).await?;
    let id = a_meeting(&mia, "Review", "2026-10-15T09:30").await?;
    register::invite(&mia, invite(&id, "ada@example.com")).await?;
    identity::set_state(&handle, "ada@example.com", identity::UserState::Disabled).await?;
    let taken = register::uninvite(&mia, invite(&id, "ada@example.com")).await;
    assert!(taken.is_ok(), "{taken:?}");
    Ok(())
}
```

Fails now with:

```
src/modules/meetings/tests/rules.rs:725:5:
Err(AppError { code: "meetings.no_such_person", params: {}, field: Some("person"), status: 400 })
```

- **Confidence:** high

### 37. Somebody who cancels their lunch order cannot order again that day

- **Where:** `src/modules/lunch/src/lunch.rs:463`

- **What happens:** An order cannot be changed, so cancelling and ordering again is the way to correct it. The check counts cancelled orders too, so the second order is refused as already ordered, though the money went back and the cut-off has not passed.

- **Code:**

```
             IF count(SELECT VALUE id FROM lunch_order
                      WHERE day = $day AND person = type::record('app_user', $person)) > 0 {{
                 THROW '{{\"code\":\"lunch.already_ordered\",\"field\":\"day\"}}'
             }};
```

- **Tried to refute:** The unique index on day and person (`src/modules/lunch/schema.surql:85`) refuses it as well. The rule "one order a person a day" may be meant this strictly, but no text says that a cancelled order uses up the day. No screen places an order today; this is reached through the API.

- **Fix size:** medium: count placed orders only, and change the index.

- **Proof:** RUN. In `src/modules/lunch/tests/rules.rs`, using the helpers of that file:

```rust
#[tokio::test]
async fn proof_somebody_who_cancelled_can_order_again() -> Result<()> {
    let w = ready("2026-10-15T09:00:00Z").await?;
    let (_, soup, rice) = menu(&w).await?;
    lunch::top_up(
        &w.handle,
        &w.person,
        TopUp {
            person: w.person.clone(),
            amount: 5_000,
            note: None,
        },
    )
    .await?;
    let one = |item: &str| {
        [NewLine {
            item: item.into(),
            quantity: 1,
        }]
    };
    let first = lunch::place_order(&w.handle, &w.person, "2026-10-15", &one(&soup), "UTC").await?;
    lunch::cancel_order(&w.handle, &w.person, &first.id, first.version, "UTC").await?;
    let second = lunch::place_order(&w.handle, &w.person, "2026-10-15", &one(&rice), "UTC").await;
    assert!(second.is_ok(), "{second:?}");
    Ok(())
}
```

Fails now with:

```
src/modules/lunch/tests/rules.rs:1030:5:
Err(AppError { code: "lunch.already_ordered", params: {}, field: Some("day"), status: 400 })
```

- **Confidence:** medium

### 38. A failed notification is reported as a failed save

- **Where:** `src/modules/meetings/src/register.rs:601`

- **What happens:** Adding an action item, inviting and cancelling first save and then notify. If the notification fails, the person sees an error though the change was kept. Pressing again adds the same action item twice. On a cancellation the guests after the failed one are not told.

- **Code:**

```
    tell(
        ctx,
        &whom,
        "meetings.alert.given",
        &now,
        serde_json::json!({ "text": text, "due": due }),
```

- **Tried to refute:** The helpdesk module has the same step and keeps the save's answer on purpose, with a test for it. Here the error is returned. It needs a failing notification, which is rare.

- **Fix size:** small: log the failure and go on, as helpdesk does.

- **Proof:** RUN. In `src/modules/meetings/tests/rules.rs`, using the helpers of that file:

```rust
#[tokio::test]
async fn proof_a_failed_bell_still_returns_the_action_item() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    signed_in(&db, &handle, "acme", "ada@example.com", Role::Staff).await?;
    let id = a_meeting(&mia, "Review", "2026-10-15T09:30").await?;
    handle
        .conn()
        .query("DEFINE FIELD OVERWRITE code ON notification TYPE string ASSERT string::len($value) = 0;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let made = register::add_action(
        &mia,
        given(&id, "ada@example.com", "2026-10-20", "Send the plan"),
    )
    .await;
    let kept = register::meeting(&mia, &id).await?;
    let kept = serde_json::to_string(&kept).expect("json").contains("Send the plan");
    assert_eq!(made.is_ok(), kept, "saved, yet answered {made:?}");
    Ok(())
}
```

Fails now with:

```
src/modules/meetings/tests/rules.rs:752:5: assertion `left == right` failed: saved, yet answered Err(AppError { code: "db.invalid_value", params: {}, field: Some("code"), status: 400 })
  left: false
 right: true
```

- **Confidence:** high

### 39. A foreign currency account cannot be added from the screen

- **Where:** `src/modules/bank/surfaces/accounts.toml:25`

- **What happens:** The action takes a currency and it can never be changed afterwards, but the form does not ask for it. Every account made on the screen is in Turkish lira, also one with a German IBAN. The euro account a euro invoice prints cannot be made there.

- **Code:**

```
type = "Form"
parent = "root"
dialog = true
icon = "plus"
title = "bank.action.add_account"
submit = "bank.add_account"
```

- **Tried to refute:** The table on the same screen has a currency column. The currency defaults to `TRY` when not sent. No other form of the module sets it.

- **Fix size:** small: one field on the form.

- **Proof:** RUN. In `src/modules/bank/tests/rules.rs`, using the helpers of that file:

```rust
#[test]
fn proof_a_new_account_s_currency_can_be_chosen() {
    let screen = xlarge_catalog::SurfaceDef::parse(include_str!("../surfaces/accounts.toml"))
        .expect("a screen");
    assert!(
        screen.components.iter().any(|c| {
            c.parent.as_deref() == Some("add")
                && c.properties.get("field").and_then(|f| f.as_str()) == Some("currency")
        }),
        "the form asks no currency"
    );
}
```

Fails now with:

```
src/modules/bank/tests/rules.rs:1872:5: the form asks no currency
```

- **Confidence:** high

### 40. Support tickets open with solved tickets under a "Not settled" filter

- **Where:** `src/modules/helpdesk/surfaces/tickets.toml:86`

- **What happens:** The filter box starts on "Not settled", but the first list is asked for with no state, which the action answers with every ticket. Solved and closed tickets are listed until the person presses Show.

- **Code:**

```
field = "state"
label = "helpdesk.field.state"
input = "choice"
options = ["unsettled", "all", "open", "in_progress", "waiting", "solved", "closed"]
option_prefix = "helpdesk.state."
default = "unsettled"
```

- **Tried to refute:** The filter is sent only when its button is pressed (`src/apps/web/src/components/form.tsx:596`), and the screen's own query names no state. In `src/modules/helpdesk/src/desk.rs:457` no state means all.

- **Fix size:** small: name the state in the screen's query, or read no state as not settled.

- **Proof:** RUN. In `src/modules/helpdesk/tests/rules.rs`, using the helpers of that file:

```rust
/// The screen opens with its filter on "unsettled" and asks with no state.
#[tokio::test]
async fn proof_the_first_look_is_what_the_filter_says() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let partner = a_customer(&handle, "Acme Kimya").await?;
    let made = proof_call(
        &mia,
        "helpdesk.create",
        serde_json::json!({ "partner": partner, "title": "Old" }),
    )
    .await?;
    handle
        .conn()
        .query("UPDATE type::record('ticket', $id) SET state = 'solved', settled_on = '2026-01-01', version = version + 1")
        .bind(("id", made["id"].as_str().expect("an id").to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let first = proof_call(&mia, "helpdesk.tickets", serde_json::json!({ "limit": 50 })).await?;
    let filter = proof_call(
        &mia,
        "helpdesk.tickets",
        serde_json::json!({ "limit": 50, "state": "unsettled" }),
    )
    .await?;
    assert_eq!(first["rows"], filter["rows"]);
    Ok(())
}
```

Fails now with:

```
src/modules/helpdesk/tests/rules.rs:933:5: assertion `left == right` failed
  left: Array [Object {... "state": String("solved") ...}]
 right: Array []
```

- **Confidence:** high

### 41. Names in a CAMT.053 file keep their XML escapes

- **Where:** `src/modules/bank/src/statement.rs:865`

- **What happens:** `Smith &amp; Sons` in the file is stored and shown as `Smith &amp; Sons`, not `Smith & Sons`. A reconciliation rule or a search for the real name does not find the line.

- **Code:**

```
        } else {
            let end = body.find('<').unwrap_or(body.len());
            text.push_str(&body[..end]);
            body = &body[end..];
```

- **Tried to refute:** The text is copied as it stands and no later step decodes it. Company names with `&` are common.

- **Fix size:** small: decode the five standard escapes and numeric ones.

- **Proof:** RUN. In `src/modules/bank/tests/statement.rs`, using the helpers of that file:

```rust
#[tokio::test]
async fn proof_an_escaped_name_is_read_as_written() -> Result<()> {
    let world = ready().await?;
    let text = "<Document><Stmt><Ntry><Amt>10</Amt><CdtDbtInd>CRDT</CdtDbtInd>\
        <BookgDt><Dt>2026-11-01</Dt></BookgDt><NtryDtls><TxDtls><RltdPties><Dbtr>\
        <Nm>Smith &amp; Sons</Nm></Dbtr></RltdPties></TxDtls></NtryDtls></Ntry></Stmt></Document>";
    let found = statement::import(&world.ctx, "Main", "camt.053", text).await?;
    assert_eq!(found.lines[0].counterparty.as_deref(), Some("Smith & Sons"));
    Ok(())
}
```

Fails now with:

```
src/modules/bank/tests/statement.rs:729:5: assertion `left == right` failed
  left: Some("Smith &amp; Sons")
 right: Some("Smith & Sons")
```

- **Confidence:** high

### 42. Lunch prices are shown a hundred times too large

- **Where:** `src/modules/lunch/surfaces/day.toml:49`

- **What happens:** A price is a whole number of kuruş. The column draws it with `money`, so 1250 is shown as 1,250.00 instead of 12.50.

- **Code:**

```
[[components.columns]]
field = "price"
label = "lunch.field.price"
format = "money"
```

- **Tried to refute:** The label reads "Price, kuruş", so a careful reader may guess, but the figure carries the lira sign and two decimals. Same cause as the project figures above.

- **Fix size:** small: the format becomes `kurus` and the label loses its unit.

- **Proof:** RUN. In `src/modules/lunch/tests/rules.rs`, using the helpers of that file:

```rust
#[test]
fn proof_a_price_in_minor_units_is_drawn_as_one() {
    let screen =
        xlarge_catalog::SurfaceDef::parse(include_str!("../surfaces/day.toml")).expect("a screen");
    let items = screen
        .components
        .iter()
        .find(|c| c.id == "items")
        .expect("the table");
    let columns = serde_json::json!(&items.properties)["columns"].clone();
    let price = columns
        .as_array()
        .expect("columns")
        .iter()
        .find(|column| column["field"] == "price")
        .expect("the price")
        .clone();
    assert_eq!(price["format"], "kurus");
}
```

Fails now with:

```
src/modules/lunch/tests/rules.rs:1051:5: assertion `left == right` failed
  left: String("money")
 right: "kurus"
```

- **Confidence:** high

### 43. Hours already billed can be invoiced again with their order

- **Where:** `src/modules/project/src/work/billing.rs:73`, `src/modules/invoice/src/invoices/orders.rs:13` (the test uses `proof_billed`, shown in the first finding)

- **What happens:** An order line that opened a project stays on the order. After its hours were billed on an invoice, "invoice a sales order" still offers the whole order and drafts the same service again. The customer can be charged twice, and nothing warns.

- **Code:**

```
    if crate::published::order_has_invoice(handle, &found.id).await? {
        return Err(AppError::conflict("invoice.order_has_an_invoice").on_field("order"));
    }
```

- **Tried to refute:** The guard looks only for an invoice made from the order; the hours' invoice is not linked to it. Nothing outside the project module reads the `project_opens` mark. Both are drafts a person still issues, and which of the two should win is a product decision. Opening a project from a line is API only today.

- **Fix size:** medium: leave marked lines out of the order's invoice, or refuse with the reason.

- **Proof:** RUN. In `src/modules/project/tests/billing.rs`, using the helpers of that file:

```rust
#[tokio::test]
async fn proof_a_line_billed_by_its_hours_is_not_invoiced_again_with_its_order() -> Result<()> {
    let world = ready().await?;
    let (order, _) = proof_billed(&world, "TRY", "0").await?;
    let again = xlarge_module_invoice::invoices::from_order(&world.ctx, &order).await;
    if let Ok(invoice) = again {
        assert!(
            invoice.lines.is_empty(),
            "{} hours of the same service are invoiced again",
            invoice.lines[0].row.qty
        );
    }
    Ok(())
}
```

Fails now with:

```
src/modules/project/tests/billing.rs:643:9: 3 hours of the same service are invoiced again
```

- **Confidence:** medium

### 44. An amount of 1.500 in a CSV statement is read as one and a half

- **Where:** `src/modules/bank/src/statement.rs:756`

- **What happens:** With a single mark before three digits, the file's 1.500 (one thousand five hundred, as Turkish and German banks write it) is stored as 1.50. Other places in the product ask about an amount with two readings.

- **Code:**

```
    let decimal = match (digits.rfind(','), digits.rfind('.')) {
        (Some(comma), Some(dot)) if comma > dot => digits.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => digits.replace(',', ""),
        (Some(_), None) => digits.replace(',', "."),
        _ => digits,
    };
```

- **Tried to refute:** When both marks are present the amount is read correctly, and MT940 and CAMT.053 are not affected. Against it: an existing test loads `10.005` and expects it rounded to 10.01, so three decimals are accepted on purpose. A plain refusal would break that test.

- **Fix size:** medium: decide the mark from the whole column, or refuse and say which line.

- **Proof:** RUN. In `src/modules/bank/tests/statement.rs`, using the helpers of that file:

```rust
#[tokio::test]
async fn proof_an_amount_with_two_readings_is_not_guessed() -> Result<()> {
    let world = ready().await?;
    let text = "day,amount,description\n2026-11-01,1.500,Rent\n";
    match statement::import(&world.ctx, "Main", "csv", text).await {
        Err(_) => {}
        Ok(found) => assert_ne!(found.lines[0].amount, d("1.50"), "1.500 became one and a half"),
    }
    Ok(())
}
```

Fails now with:

```
src/modules/bank/tests/statement.rs:717:22: assertion `left != right` failed: 1.500 became one and a half
  left: 1.5
 right: 1.50
```

- **Confidence:** medium

## What was read

### stock

Read in full: `src/`, `schema.surql`, `extends.surql`, `module.toml`, `README.md`, every file in `surfaces/`, the English help. Read in part: `tests/` (names of all, bodies of the ones near a finding), the module contract (about two thirds), and the callers in sales, manufacturing, purchase and the server's hand-on port only where a finding touched them. Not read: the dictionaries, the Turkish and German help, the callers in the till, repair, subcontracting, equipment, service and laboratory modules, and the browser tests beyond the stock ones. Of the last 60 commits, the list and three file summaries were read, not every diff.

### bank, departments, helpdesk, lunch, meetings, project, stats

Read in full: source, schema, screens, English help and tests of departments, lunch, stats and helpdesk; source, schema and screens of meetings, bank and project; bank tests `rules.rs`, `statement.rs` and `epc.rs`.

Not read in full: about twenty lines in the middle of `src/modules/meetings/src/calendar/reminders.rs`; bank tests `intercompany.rs` (not opened) and `company.rs` (first part only); project tests `company.rs`, `plan.rs` and `slice.rs` (parts); Turkish and German help and texts. Callers in other modules were read only where a finding depends on them (sales, invoice, the web client's forms and formats).

Every test above was run once and failed as quoted. The calendar time zone test was corrected and run a second time; the quoted result is from that run.

## Dropped

### stock

- A shelf put under another warehouse of the same company keeps its old warehouse: true (a test showed `ANA`), but no screen or rule was found where the difference shows.
- Issue, transfer, scrap and transfer documents take no size: a comment says it is meant. A size can be received, sold, returned and counted, but not moved; worth a wish, not a defect.
- A receipt or an issue to scrap makes no entry in the books: the help says so.
- A shelf holding our goods and consigned goods of one product cannot be opened for a stocktake (two rows, one unique line): nothing in the product writes an owner yet.
- Putaway rules are read only by the route's receipt and the transfers, which the ordinary receipt does not use: unfinished rather than wrong.
- `stock.cost` for a product with sizes shows the default size only: same root as the value finding.
- Carrier fees, bands and rounding, landed cost sharing, minor units: looked right.
- The workspace's day: every day read comes from the caller's `today`; the 24-hour job and the batch alerts are right about it.
- Lists: places, batches, on hand, moves, notes, counts, transfers and warehouses page with a stable cursor. Requests, carriers and pick lists are answered whole, with no silent limit.
- A second writer reading a move's answer (`LIMIT 2` by time): the rows are read inside the writer's own transaction; no wrong answer was found.
- A pick list cannot be cancelled or shortened: a missing action, not an error.
- One warehouse serial for packages taken by two at once: the second is refused, not lost.

### bank, departments, helpdesk, lunch, meetings, project, stats

- A file attached to a helpdesk reply is not in the thread's columns: whether another part of the screen lists a record's files was not settled.
- An article's tags can be set when it is written but not seen or changed on its screen: a missing feature.
- A meeting's title and time cannot be changed on its screen: a missing feature.
- My timesheet shows only the current week, though the action takes a day: a missing feature.
- An archived bank account is on no list: only matters once archiving works.
- Project billing resumed with an earlier "Up to" date: the rest stays claimed and the next billing takes it.
- Monthly repeats move from the 31st to the 28th after February: usual behaviour, nothing promises otherwise.
- Effect names in an experiment can clash when a factor is called AB: too unlikely.
- Helpdesk due times in whole days, and a message on a solved ticket not reopening it: documented.
- Cheque forms without a currency: the help says lira only.
- The first cheque number box sent as text: the browser test covers it.
- Departments: nothing found.
