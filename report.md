# Modules 5: reading report

Modules: accounting, calibration, currency, expense, manufacturing, qms, repair, uom.

Read at `main` of yerly-tech/xlarge, commit `ded65fa73cc3f01a22df151e1992e71e11c2dc13` (2026-12-30). No product code was changed.

43 findings: 38 have a temporary test that states the right behaviour, was run and fails today; 5 were only read. Each entry says which, and names any part of it that was only read. A few turn on what was intended, and they say so. The temporary tests are quoted here and are not in the repository.

## In short

1. One document over a blocking budget stops the whole posting run (test run, high)
2. A claim settled from an advance can still be paid in full (test run, high)
3. A refused re-invoice leaves lines on the customer's order, and the retry writes them again (test run, high)
4. An expense in lira is written on a euro order as the same number of euros (test run, high)
5. The Pay form sends 102 for a claim paid by company card (test run, high)
6. Two lines on one account in one entry are each checked alone against a blocking budget (test run, high)
7. A reversal uses up a cost centre's budget instead of giving it back (test run, high)
8. Budgets of two periods on one account each show the spending of both (test run, high)
9. A new budget cannot be given its first line from the screen (test run, high)
10. An order added to one already accrued is not accrued, and the answer is a success (test run, high)
11. One deferral in a closed month stops all the others (test run, high)
12. The profile change form does not offer 39 posting profiles (test run, high)
13. A draft invoice from another company's claim is written in the current company (test run, high)
14. Emptying VAT, note or re-invoice product says it saved and changes nothing (test run, high)
15. The 51st budget line is saved and answered with an error (test run, high)
16. A receipt total of "1,250" is read as 1.25 (test run, medium)
17. The cost centre search does not find names whose non-English letters differ in case (test run, high)
18. A hand entry on a customer's or supplier's account cannot name them (read only, high)
19. Screens show a record id where a name or code is meant (read only, high)
20. A receipt cannot be added to an expense line that exists (read only, medium)
21. The unit list shows a stored code for what a unit measures (read only, high)
22. Cancelling an order while a run is open locks its work centre for good (test run, high)
23. Finishing an order with a long team name moves the goods and leaves the order stuck (test run, high)
24. The steps of a batch record cannot be recorded or verified from the screen (test run, high)
25. A work centre is looked up by its code alone, so another company's centre is used (test run, high)
26. A calibration certificate is recorded on another company's instrument with the same code (test run, high)
27. A batch's tree and taking an order apart mix two companies' orders of the same number (test run, high)
28. One product with two active bills stops planning for every product (test run, high)
29. A sale of a kit ignores how many kits the bill yields (test run, high)
30. A bill that does not divide evenly asks for a hair more than there is (test run, high)
31. Scrap typed without a reason is dropped without a word (test run, high)
32. Merging two drafts asks for a number and wants an id (test run, high)
33. Planning proposes to make a kit that can never be confirmed (test run, high)
34. Bill 501 is not seen by the supply of a sale or by the subcontracting picker (test run, high)
35. A serial typed in small letters loses its warranty (test run, high)
36. A product received for repair cannot be given back once the repair is cancelled (test run, high)
37. A repair opened without a customer can never get one (test run, high)
38. Receiving a unit twice at the same moment puts two in stock (test run, high)
39. A planning suggestion pressed twice at once makes two orders (test run, medium)
40. The yearly report counts corrective actions by the UTC year (test run, high)
41. A work centre's minutes a day cannot be emptied (test run, high)
42. The floor, OEE and causes screens stop at 200 work centres, inactive ones counted (test run, high)
43. Labour on a repair or a service job takes the VAT code as free text (read only, medium)

## Findings: accounting, currency, uom, expense

Paths are under `src/modules/`. The tests sit in `accounting/tests/zz_tmp_5a.rs` and `expense/tests/zz_tmp_5a.rs`, with their shared helpers; each asserts the right behaviour and fails on `ded65fa`.

### 1. One document over a blocking budget stops the whole posting run

- **Where:** `src/modules/accounting/src/posting/run.rs:235`, `src/modules/accounting/schema.surql:280`
- **What happens:** The owner sets a budget that blocks. One delivery, bill or scrap goes past it. The run answers an error at that document, so every document after it stays unposted, and the next run stops at the same place. The run's own list of refused documents is lost too.
- **Code:**
```
            Err(err)
                if says_another_run_wrote(&err.code, standing.is_some())
                    && crate::posting::standing(handle, &document.document)
                        .await?
                        .is_some() => {}
            Err(err) => return Err(err),
```
- **Tried to refute:** A missing profile or account goes into `ran.refused` and the run goes on; only the write itself does not. No caller catches this code. The README says the budget refuses the entry, not the run.
- **Fix size:** small: put a refused write into `ran.refused` and continue; keep returning database faults.
- **Proof:** RUN, fails:
```
the scrap after it was never posted; the run answered Err(AppError { code: "accounting.budget_exceeded", params: {"amount": "100", ..., "usage": "150"}, ... })
```
```rust
#[tokio::test]
async fn zz5a_one_document_a_budget_refuses_does_not_stop_the_run() -> Result<()> {
    let world = ready().await?;
    let made = a_budget(&world, "Cost", "2026-01-01", "2026-12-31", "block").await?;
    watch(&world, &made, "621", None, "100").await?;
    for (document, kind, amount) in [
        ("delivery:A", "delivery.cost", "150"),
        ("stock_move:B", "stock.scrap", "30"),
    ] {
        intake::keep(
            &world.ctx,
            &json!({ "document": document, "kind": kind, "day": "2026-09-30",
                     "reference": document, "amount": amount }),
        )
        .await?;
    }
    let ran = posting::run(&world.ctx).await;
    let scrap = crate::posting::posted(&world.handle, "stock_move:B").await?;
    assert!(
        !scrap.is_empty(),
        "the scrap after it was never posted; the run answered {ran:?}"
    );
    Ok(())
}
```
- **Confidence:** high

### 2. A claim settled from an advance can still be paid in full

- **Where:** `src/modules/expense/src/claims.rs:849`, `src/modules/expense/src/claims.rs:248`, `src/modules/expense/src/advances.rs:235`
- **What happens:** A person got 1000 in advance and spent 800. The manager settles the claim against the advance. The claim still offers Pay, and paying it records the whole 800 as paid out again, in the books too.
- **Code:**
```
    if was.state != "approved" {
        return Err(AppError::new("expense.not_now").on_field("state"));
    }
// may_pay: row.state == "approved" && admin,
```
- **Tried to refute:** `pay` never reads `expense_advance_use`, and settling does not change the claim's state. The README names no order between the two. The opposite order (settle a claim that is already paid) is also accepted.
- **Fix size:** medium: refuse to pay a settled claim and hide Pay; what a settled claim's state and books entry should be is a decision for the maintainer.
- **Proof:** RUN, fails:
```
offered: true, and the whole claim was paid again from Ok((Some("102"), Some(800)))
```
```rust
#[tokio::test]
async fn zz5a_a_claim_settled_from_an_advance_is_not_paid_again() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    let advance = advances::grant(
        &manager,
        NewAdvance {
            person: "ada@example.com".into(),
            amount: d("1000"),
            day: Some("2026-10-01".into()),
            account: Some("100".into()),
            note: None,
        },
    )
    .await?;
    let claim = approved(&ada, &manager, "800").await?;
    advances::settle(
        &manager,
        Settling {
            advance: advance.id,
            claim: claim.listed.row.id.clone(),
        },
    )
    .await?;
    let shown = claims::claim(&manager, &claim.listed.row.id).await?;
    let paid = claims::pay(
        &manager,
        Paying {
            id: shown.listed.row.id.clone(),
            version: shown.listed.row.version,
            account: None,
            day: None,
        },
    )
    .await;
    assert!(
        !shown.may_pay && paid.is_err(),
        "offered: {}, and the whole claim was paid again from {:?}",
        shown.may_pay,
        paid.map(|claim| (claim.listed.row.paid_from, claim.listed.row.asked))
    );
    Ok(())
}
```
- **Confidence:** high

### 3. A refused re-invoice leaves lines on the customer's order, and the retry writes them again

- **Where:** `src/modules/expense/src/reinvoice.rs:234`
- **What happens:** A claim has two expenses, and the second category's product has no sales VAT. Re-invoicing onto an open order is refused, but the first line is already on it. After the VAT is set, the second try writes both lines, so the customer is billed twice for the first.
- **Code:**
```
    for line in lines {
        xlarge_module_sales::published::add_priced_line(
            ctx,
            PricedLine {
                order: Some(open.id.clone()),
                product: Some(line.sku.clone()),
```
- **Tried to refute:** The draft invoice path checks VAT for all lines before it writes (`sales_vat`); this path does not. The comment at line 317 accepts lines left behind when the final record fails, not this ordinary refusal. The README says "A second click writes nothing."
- **Fix size:** small for the VAT case: call `sales_vat` on every line first. Medium for all cases: write the lines in one transaction.
- **Proof:** RUN, fails:
```
assertion `left == right` failed: refused with sales.vat_required, 1 lines left behind, then Ok(true)
  left: 4
 right: 3
```
```rust
#[tokio::test]
async fn zz5a_a_refused_re_invoice_leaves_nothing_on_the_order() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = selling(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    let partner = customer(&handle, "Ankara Ltd").await?;
    reinvoice_product(&manager, "REINV").await?;
    // The meals category's product has no sales VAT yet.
    let id = xlarge_module_products::published::bring(
        &handle,
        xlarge_module_products::published::Brought {
            sku: "MEAL".into(),
            name: "Recharged meal".into(),
            barcode: None,
            customs_code: None,
            kind: "service".into(),
            unit: "PCS".into(),
        },
    )
    .await?;
    let meals = xlarge_module_expense::categories::get(&handle, "meals").await?;
    xlarge_module_expense::categories::update(
        &handle,
        xlarge_module_expense::model::CategoryChange {
            id: meals.id,
            version: Some(meals.version),
            name: None,
            account: None,
            reinvoice_product: Some("MEAL".into()),
        },
    )
    .await?;
    let open = confirmed_order(&manager, &partner).await?;
    let before = open.lines.len();
    let claim = claims::create(
        &ada,
        NewClaim {
            title: "Visit".into(),
            period: Some("2026-10".into()),
        },
    )
    .await?;
    let mut claim = claim;
    for (day, category) in [("2026-10-02", "travel"), ("2026-10-03", "meals")] {
        claim = claims::add_line(
            &ada,
            NewLine {
                id: claim.listed.row.id.clone(),
                day: day.into(),
                category: category.into(),
                gross: d("100"),
                vat_code: None,
                note: None,
                file: None,
            },
        )
        .await?;
    }
    let claim = claims::submit(&ada, at(&claim)).await?;
    let claim = claims::approve(&manager, at(&claim)).await?;
    let refused =
        xlarge_module_expense::reinvoice::reinvoice(&manager, asking(&claim, &partner, None))
            .await
            .expect_err("no sales VAT on the meal");
    let left = xlarge_module_sales::orders::get(&handle, &open.row.id).await?.lines.len();
    // The person sets the VAT and tries again.
    xlarge_module_sales::actions::set_price(
        &manager,
        xlarge_module_sales::model::SettingPrice {
            id: format!("product:{id}"),
            version: None,
            price: Some(Some(d("1.00"))),
            vat: Some(Some("KDV20".into())),
        },
    )
    .await?;
    let again =
        xlarge_module_expense::reinvoice::reinvoice(&manager, asking(&claim, &partner, None)).await;
    let order = xlarge_module_sales::orders::get(&handle, &open.row.id).await?;
    assert_eq!(
        order.lines.len(),
        before + 2,
        "refused with {}, {} lines left behind, then {:?}",
        refused.code,
        left - before,
        again.map(|claim| claim.listed.row.reinvoiced_at.is_some())
    );
    Ok(())
}
```
- **Confidence:** high

### 4. An expense in lira is written on a euro order as the same number of euros

- **Where:** `src/modules/expense/src/reinvoice.rs:242`
- **What happens:** The customer's open order is in EUR. Re-invoicing a claim of 1000 TRY net puts a line of 1000 EUR on it.
- **Code:**
```
                description: line.description.clone(),
                qty: Decimal::ONE,
                unit_price: line.net,
                vat_code: line.vat.clone(),
```
- **Tried to refute:** The open order carries no currency on this path, a price given to `add_priced_line` is stored as it is, and nothing compares it with the claim's currency. The order was confirmed and picked by the normal path.
- **Fix size:** medium: refuse an order in another currency, or convert at the day's rate (the choice is the maintainer's).
- **Proof:** RUN, fails:
```
1000 TRY became 1000 EUR
```
```rust
#[tokio::test]
async fn zz5a_a_lira_expense_is_not_written_as_euros() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = selling(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    let partner = customer(&handle, "Berlin GmbH").await?;
    reinvoice_product(&manager, "REINV").await?;
    let order = order_in(&manager, &partner, Some("EUR")).await?;
    assert_eq!(order.row.currency, "EUR");
    let claim = approved(&ada, &manager, "1200").await?;
    assert_eq!(claim.listed.row.currency, "TRY");
    let billed =
        xlarge_module_expense::reinvoice::reinvoice(&manager, asking(&claim, &partner, None)).await;
    let order = xlarge_module_sales::orders::get(&handle, &order.row.id).await?;
    let last = order.lines.last().expect("a line");
    assert!(
        billed.is_err() || last.row.unit_price != d("1000.00"),
        "1000 TRY became {} {}",
        last.row.unit_price,
        order.row.currency
    );
    Ok(())
}
```
- **Confidence:** high

### 5. The Pay form sends 102 for a claim paid by company card

- **Where:** `src/modules/expense/surfaces/claim.toml:92`, `src/modules/expense/src/claims.rs:862`
- **What happens:** A claim is on a company card whose account is 329. The Pay dialog opens with 102 filled in. Pressing Pay books it from 102, so the card's account is never used from the screen.
- **Code:**
```
field = "account"
label = "expense.field.paid_from"
input = "text"
example = "102"
default = "102"
checks = ["required"]
```
- **Tried to refute:** `pay` falls back to the card's account only when no account is sent, and the field is required with a fixed default. An existing test covers the action without an account, not the form.
- **Fix size:** small: give the claim a `pay_from` value and point the default at it.
- **Proof:** RUN, fails:
```
assertion `left == right` failed
  left: Some("102")
 right: Some("329")
```
```rust
#[tokio::test]
async fn zz5a_the_pay_form_starts_at_the_card_s_account() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    cards::add(
        &manager,
        NewCard {
            name: "Travel card".into(),
            account: Some("329".into()),
            last_four: None,
        },
    )
    .await?;
    let claim = claims::create(
        &ada,
        NewClaim {
            title: "Visit".into(),
            period: Some("2026-10".into()),
        },
    )
    .await?;
    let claim = cards::set_on_claim(
        &ada,
        CardOnClaim {
            id: claim.listed.row.id.clone(),
            version: claim.listed.row.version,
            card: Some("Travel card".into()),
        },
    )
    .await?;
    let claim = claims::add_line(
        &ada,
        NewLine {
            id: claim.listed.row.id.clone(),
            day: "2026-10-02".into(),
            category: "travel".into(),
            gross: d("100"),
            vat_code: None,
            note: None,
            file: None,
        },
    )
    .await?;
    let claim = claims::submit(&ada, at(&claim)).await?;
    let claim = claims::approve(&manager, at(&claim)).await?;
    // What the form sends when the person presses its button untouched.
    let screen = xlarge_catalog::SurfaceDef::parse(include_str!("../surfaces/claim.toml"))
        .expect("a screen");
    let field = json!(
        &screen
            .components
            .iter()
            .find(|part| part.id == "pay_account")
            .expect("the field")
            .properties
    );
    let default = field["default"].as_str().expect("a default");
    let data = json!({ "claim": claim });
    let sent = match default.strip_prefix('/') {
        Some(_) => data.pointer(default).and_then(|v| v.as_str()).unwrap_or_default(),
        None => default,
    };
    let paid = claims::pay(
        &manager,
        Paying {
            id: claim.listed.row.id.clone(),
            version: claim.listed.row.version,
            account: Some(sent.to_string()),
            day: None,
        },
    )
    .await?;
    assert_eq!(paid.listed.row.paid_from.as_deref(), Some("329"));
    Ok(())
}
```
- **Confidence:** high

### 6. Two lines on one account in one entry are each checked alone against a blocking budget

- **Where:** `src/modules/accounting/schema.surql:264`
- **What happens:** A budget blocks at 100. One entry with two lines of 60 on that account is accepted: 120 is booked.
- **Code:**
```
                LET $own = IF $hit.analytic = NONE THEN $line.debit - $line.credit
...
                LET $flat = array::flatten((SELECT VALUE lines FROM journal_entry
                    WHERE day >= $hit.first_day AND day <= $hit.last_day
                      AND (ledger ?? 'VUK') = 'VUK' AND id != $after.id));
```
- **Tried to refute:** The comment above the event says "this entry's own matching lines added in", but `$own` is the current line only and the stored sum leaves the whole entry out.
- **Fix size:** small: sum all of the entry's lines on that account (and cost centre) into `$own`.
- **Proof:** RUN, fails:
```
120 was let past a blocking budget of 100
```
```rust
#[tokio::test]
async fn zz5a_two_lines_of_one_entry_count_together() -> Result<()> {
    let world = ready().await?;
    let made = a_budget(&world, "Office", "2026-01-01", "2026-12-31", "block").await?;
    watch(&world, &made, "770", None, "100").await?;
    let written = ledger::add_entry(
        &world.ctx,
        entry(
            "2026-09-15",
            vec![
                line("770", Some("60"), None),
                line("770", Some("60"), None),
                line("100", None, Some("120")),
            ],
        ),
    )
    .await;
    assert!(
        written.is_err(),
        "120 was let past a blocking budget of 100"
    );
    Ok(())
}
```
- **Confidence:** high

### 7. A reversal uses up a cost centre's budget instead of giving it back

- **Where:** `src/modules/accounting/schema.surql:265`, `src/modules/accounting/src/budget.rs:216`
- **What happens:** A cost centre has 100 and 60 is booked on it. Reversing that entry counts as another 60 and is refused with a usage of 120. Under a warning budget the screen shows 120 spent where nothing was. For an income account the figure goes below nought, so the budget never blocks.
- **Code:**
```
                    ELSE math::sum(array::map(
                        array::filter($line.analytic ?? [], |$p| <string> $hit.analytic = $p.account),
                        |$p| $p.kurus)) / $scale END;
```
- **Tried to refute:** Portions are stored without a sign, and the side is on the line. `analytic::report` applies the side; the event and `usage` do not. Budgets without a cost centre use debit minus credit and are right.
- **Fix size:** small: sign the portion by the line's side in both places. An event change needs a schema version.
- **Proof:** RUN, fails:
```
the reversal was refused: Err(AppError { code: "accounting.budget_exceeded", params: {"amount": "100", ..., "usage": "120"}, ... })
```
```rust
#[tokio::test]
async fn zz5a_a_reversal_gives_a_cost_centre_its_budget_back() -> Result<()> {
    let world = ready().await?;
    analytic::seed(&world.handle).await?;
    let centre = analytic::plans(&world.handle).await?[0].accounts[0].id.clone();
    analytic::add_model(
        &world.ctx,
        serde_json::from_value(json!({ "code": "COST", "name": "Cost", "account": "621",
            "shares": [{ "account": centre, "percent": "100" }] }))
        .expect("a model"),
    )
    .await?;
    let made = a_budget(&world, "Cost", "2026-01-01", "2026-12-31", "block").await?;
    watch(&world, &made, "621", Some(centre), "100").await?;
    intake::keep(
        &world.ctx,
        &json!({ "document": "delivery:A", "kind": "delivery.cost", "day": "2026-09-30",
                 "reference": "delivery:A", "amount": "60" }),
    )
    .await?;
    posting::run(&world.ctx).await?;
    let found = ledger::entries(&world.handle, Page::default()).await?.rows;
    let reversed = ledger::reverse(
        &world.ctx,
        Reversing {
            id: found[0].id.clone(),
            day: None,
            reason: None,
        },
    )
    .await;
    assert!(reversed.is_ok(), "the reversal was refused: {reversed:?}");
    let rows = budget::list(&world.ctx, Page::default(), Filter::default())
        .await?
        .rows;
    assert_eq!(rows[0].actual, Decimal::ZERO);
    Ok(())
}
```
- **Confidence:** high

### 8. Budgets of two periods on one account each show the spending of both

- **Where:** `src/modules/accounting/src/budget.rs:285`, `src/modules/accounting/src/budget.rs:214`
- **What happens:** There is one budget for January to June and one for July to December. 40 spent in February shows on both, so the budgets screen reports spending, and overruns, that did not happen in that period.
- **Code:**
```
    let from = rows.iter().map(|row| row.first_day.as_str()).min();
    let to = rows.iter().map(|row| row.last_day.as_str()).max();
...
    let own = flat.iter().filter(|entry| entry.account == line.account);
```
- **Tried to refute:** The journal is read from the earliest first day to the latest last day of all lines, and the lines kept from it carry no day. The README says "over the line's days". The blocking event uses each budget's own days.
- **Fix size:** small: keep the entry's day on `FlatLine` and compare it in `usage`.
- **Proof:** RUN, fails:
```
assertion `left == right` failed: February was read into July to December
  left: 40
 right: 0
```
```rust
#[tokio::test]
async fn zz5a_a_budget_line_reads_only_its_own_days() -> Result<()> {
    let world = ready().await?;
    let first = a_budget(&world, "First half", "2026-01-01", "2026-06-30", "warn").await?;
    let second = a_budget(&world, "Second half", "2026-07-01", "2026-12-31", "warn").await?;
    watch(&world, &first, "770", None, "100").await?;
    watch(&world, &second, "770", None, "100").await?;
    ledger::add_entry(
        &world.ctx,
        entry(
            "2026-02-10",
            vec![line("770", Some("40"), None), line("100", None, Some("40"))],
        ),
    )
    .await?;
    let rows = budget::list(&world.ctx, Page::default(), Filter::default())
        .await?
        .rows;
    let actual = |name: &str| rows.iter().find(|row| row.budget_name == name).expect(name).actual;
    assert_eq!(actual("First half"), d("40"));
    assert_eq!(actual("Second half"), d("0"), "February was read into July to December");
    Ok(())
}
```
- **Confidence:** high

### 9. A new budget cannot be given its first line from the screen

- **Where:** `src/modules/accounting/surfaces/budgets.toml:90`
- **What happens:** The owner adds a budget. It does not appear in the table, and the line form does not offer it, because both read budget lines and it has none. The feature cannot be started from the screen.
- **Code:**
```
from = "accounting.budgets"
show = "budgetName"
value = "budget"
checks = ["required"]
```
- **Tried to refute:** `accounting.budgets` selects from `budget_line`. No other screen lists budgets. The screen walk creates a line through the action first, with a comment that the picker needs one (`src/apps/server/src/screen_walks/every_field.rs`).
- **Fix size:** small to medium: a list of budgets for the picker, and new budgets shown in the table.
- **Proof:** RUN, fails:
```
the line form's picker does not offer the new budget: {"rows":[]}
```
```rust
#[tokio::test]
async fn zz5a_a_new_budget_can_be_picked_for_its_first_line() -> Result<()> {
    let world = ready().await?;
    let made = a_budget(&world, "Office", "2026-01-01", "2026-12-31", "warn").await?;
    let offered = call(&world, "accounting.budgets", json!({ "limit": 200 })).await?;
    let rows = offered["rows"].as_array().expect("rows");
    assert!(
        rows.iter().any(|row| row["budget"] == json!(made)),
        "the line form's picker does not offer the new budget: {offered}"
    );
    Ok(())
}
```
- **Confidence:** high

### 10. An order added to one already accrued is not accrued, and the answer is a success

- **Where:** `src/modules/accounting/src/accrued.rs:433`, `src/modules/accounting/src/accrued.rs:780`
- **What happens:** Order A is accrued for the end of August. Later the accountant picks A and B for the same day. The answer is A's old pair; B is never accrued and nothing says so.
- **Code:**
```
    if let Some(found) = existing(ctx.handle(), expected, &cutoff, &company).await? {
        return resume(ctx, found, expected).await;
    }
```
- **Tried to refute:** `existing` matches when any one line is already accrued. It is meant for a retry of the same preview. The picker (`eligible_rows` in `src/apps/server/src/accrued.rs`) does not leave out orders accrued before.
- **Fix size:** small: adopt the old pair only when its lines are the same set; otherwise refuse and name the order.
- **Proof:** RUN, fails:
```
order B was not accrued and the answer is a success: Ok(PostedPair { ..., day: "2026-08-31", reversal_day: "2026-09-01" })
```
```rust
#[tokio::test]
async fn zz5a_an_order_added_to_one_already_accrued_is_accrued_or_refused() -> Result<()> {
    let world = ready().await?;
    let of = |orders: Vec<SourceOrder>| {
        accrued::preview(
            Direction::Sale,
            orders,
            Currency {
                code: "TRY".into(),
                places: 2,
            },
        )
        .expect("a preview")
    };
    let one = of(vec![order("a")]);
    accrued::post(&world.ctx, &one, one.clone(), "2026-08-31", "general").await?;
    let both = of(vec![order("a"), order("b")]);
    let posted = accrued::post(&world.ctx, &both, both.clone(), "2026-08-31", "general").await;
    let mut response = world
        .handle
        .conn()
        .query("SELECT VALUE line FROM accrual_line WHERE line = 'b-line'")
        .await?;
    let kept: Vec<String> = response.take(0)?;
    assert!(
        posted.is_err() || kept.len() == 1,
        "order B was not accrued and the answer is a success: {posted:?}"
    );
    Ok(())
}
```
- **Confidence:** high

### 11. One deferral in a closed month stops all the others

- **Where:** `src/modules/accounting/src/deferral.rs:381`
- **What happens:** A schedule has a month that is closed and not yet recognised. Recognising through March stops there with `accounting.period_closed`, and other schedules with open months are not posted until that month is dealt with.
- **Code:**
```
                Err(err) if err.code == "db.duplicate" => {
                    entry_for_posting(handle, &posting).await?.ok_or(err)?
                }
                Err(err) => return Err(err),
            };
```
- **Tried to refute:** Automatic posting had the same shape and was changed to leave the refused one and go on (920ca99, test `a_refused_draft_does_not_hold_the_others`). This loop was not.
- **Fix size:** small: collect refusals per schedule, go on, and answer them with the count.
- **Proof:** RUN, fails:
```
assertion `left == right` failed: March is open and was not posted; the run answered Err(AppError { code: "accounting.period_closed", ... })
  left: []
 right: ["2026-03"]
```
```rust
#[tokio::test]
async fn zz5a_a_schedule_in_a_closed_month_does_not_hold_the_others() -> Result<()> {
    let world = ready().await?;
    let spread = |start: &str| NewDeferral {
        kind: "expense".into(),
        account: "770".into(),
        amount: d("100"),
        start: start.into(),
        months: 1,
        description: format!("From {start}"),
    };
    deferral::add(&world.ctx, spread("2026-01")).await?;
    let later = deferral::add(&world.ctx, spread("2026-03")).await?;
    ledger::close(
        &world.ctx,
        Closing {
            id: "2026-01".into(),
        },
    )
    .await?;
    let ran = deferral::recognize(
        &world.ctx,
        RecognizeAsk {
            day: "2026-03-31".into(),
        },
    )
    .await;
    let mut response = world
        .handle
        .conn()
        .query("SELECT VALUE period FROM deferral_slice WHERE deferral = type::record('deferral', $id)")
        .bind(("id", later.id))
        .await?;
    let slices: Vec<String> = response.take(0)?;
    assert_eq!(
        slices,
        vec!["2026-03".to_string()],
        "March is open and was not posted; the run answered {ran:?}"
    );
    Ok(())
}
```
- **Confidence:** high

### 12. The profile change form does not offer 39 posting profiles

- **Where:** `src/modules/accounting/surfaces/profiles.toml:47`
- **What happens:** The README tells the owner to put the withholding account on `credit.price` and `debit.note`. The form's list has neither, nor payroll, exchange difference, counter, service, stocktake and other profiles. The table shows them; the screen cannot change them.
- **Code:**
```
options = ["sale.home", "sale.abroad", "payment.cash", ... 29 in all]
```
- **Tried to refute:** The list is typed by hand and the seeded profiles have outgrown it. The columns have no edit, and there is no other form.
- **Fix size:** small: read the choices from the profiles instead of a fixed list, or add the missing ones with a test that compares the two.
- **Proof:** RUN, fails:
```
39 not offered: ["accrual.purchase", ..., "credit.price", "credit.price.abroad", "debit.note", "debit.note.abroad", ..., "payroll.closed", ..., "subcontract.fee"]
```
```rust
#[tokio::test]
async fn zz5a_the_change_form_offers_every_profile() -> Result<()> {
    let world = ready().await?;
    let screen = xlarge_catalog::SurfaceDef::parse(include_str!("../surfaces/profiles.toml"))
        .expect("a screen");
    let which = &screen
        .components
        .iter()
        .find(|part| part.id == "which")
        .expect("which")
        .properties;
    let options = json!(which)["options"].as_array().expect("options").clone();
    let missing: Vec<String> = posting::profiles(&world.handle)
        .await?
        .into_iter()
        .map(|profile| profile.id)
        .filter(|id| !options.contains(&json!(id)))
        .collect();
    assert!(missing.is_empty(), "{} not offered: {missing:?}", missing.len());
    Ok(())
}
```
- **Confidence:** high

### 13. A draft invoice from another company's claim is written in the current company

- **Where:** `src/modules/expense/src/reinvoice.rs:223`
- **What happens:** A manager works in company A and re-invoices a claim of company B. The draft invoice is company A's, while the claim's own books entries go to B.
- **Code:**
```
        let id = xlarge_module_invoice::published::draft(
            ctx,
            xlarge_module_invoice::published::DraftInvoice {
                partner: partner.to_string(),
```
- **Tried to refute:** Approving and paying use the claim's company (`was.company`), and a rules test holds that. The invoice module has `draft_in_company`; this call does not use it.
- **Fix size:** small: call `draft_in_company` with the claim's company. Open orders should be limited to the same company.
- **Proof:** RUN, fails:
```
assertion `left == right` failed: the draft invoice's company
  left: Some("the")
 right: Some("south")
```
```rust
#[tokio::test]
async fn zz5a_a_claim_is_billed_by_its_own_company() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = selling(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    let partner = customer(&handle, "Ankara Ltd").await?;
    reinvoice_product(&manager, "REINV").await?;
    let session = manager.principal().session.clone().expect("a session");
    identity::add_company(
        &handle,
        Some(&session),
        manager.actor(),
        &["the".to_string()],
        Some("the"),
        "south",
        "South",
    )
    .await?;
    for person in [ada.actor(), manager.actor()] {
        for company in ["the", "south"] {
            identity::add_company_member(&handle, company, person).await?;
        }
    }
    let working = async |email: &str, company: &str| -> Result<Ctx> {
        let grant = identity::sign_in(&handle, email, "a long enough password").await?;
        let home = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
        let session = home.principal().session.clone().expect("a session");
        identity::set_current_company(&handle, &session, home.actor(), company).await?;
        Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await
    };
    let ada = working("ada@example.com", "south").await?;
    let manager = working("mia@example.com", "the").await?;
    let claim = approved(&ada, &manager, "1200").await?;
    assert_eq!(claim.listed.row.company, "south");
    let claim =
        xlarge_module_expense::reinvoice::reinvoice(&manager, asking(&claim, &partner, None))
            .await?;
    let advice = xlarge_module_expense::reinvoice::row(
        &handle,
        claim.listed.row.reinvoice.as_deref().expect("a re-invoice"),
    )
    .await?;
    let mut response = handle
        .conn()
        .query("SELECT VALUE record::id(company ?? type::record('company', 'the')) FROM type::record('invoice', $id)")
        .bind(("id", advice.invoice.expect("a draft invoice")))
        .await?;
    let company: Option<String> = response.take(0)?;
    assert_eq!(company.as_deref(), Some("south"), "the draft invoice's company");
    Ok(())
}
```
- **Confidence:** high

### 14. Emptying VAT, note or re-invoice product says it saved and changes nothing

- **Where:** `src/modules/expense/src/model.rs:363`, `src/modules/expense/src/model.rs:365`, `src/modules/expense/src/model.rs:45`
- **What happens:** On a draft line the person clears the VAT code or the note and saves. The old value, and the VAT amount, stay. The re-invoice product of a category behaves the same.
- **Code:**
```
    /// Empty for no VAT.
    #[serde(default)]
    pub vat_code: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
```
- **Tried to refute:** The web client sends `null` for an emptied box (`src/apps/web/src/components/detail.tsx:433`), and here `null` reads as absent, which keeps the value. The module contract (rule 17) asks for the two to be told apart. An empty string would clear it, but the screen does not send one.
- **Fix size:** small: `wire::mentioned` on the three fields.
- **Proof:** RUN, fails:
```
note "Taxi" and VAT "KDV20A" ("20" of it) are still there
```
```rust
#[tokio::test]
async fn zz5a_an_emptied_box_clears_its_value() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    let claim = claims::create(
        &ada,
        NewClaim {
            title: "Visit".into(),
            period: Some("2026-10".into()),
        },
    )
    .await?;
    let claim = claims::add_line(
        &ada,
        NewLine {
            id: claim.listed.row.id.clone(),
            day: "2026-10-02".into(),
            category: "travel".into(),
            gross: d("120"),
            vat_code: Some("KDV20A".into()),
            note: Some("Taxi".into()),
            file: None,
        },
    )
    .await?;
    let id = claim.lines[0].id.clone();
    // What the screen sends for a box somebody emptied (contract rule 17).
    let note = call(&ada, "expense.update_line", json!({ "id": id, "version": null, "note": null })).await;
    let note = match note {
        Ok(answer) => answer,
        Err(_) => call(&ada, "expense.update_line", json!({ "id": id, "note": null })).await?,
    };
    let vat = call(&ada, "expense.update_line", json!({ "id": id, "vatCode": null })).await?;
    assert!(
        note["note"].is_null() && vat["vatCode"].is_null(),
        "note {} and VAT {} ({} of it) are still there",
        note["note"],
        vat["vatCode"],
        vat["vat"]
    );
    Ok(())
}
```
- **Confidence:** high (the category field was read only)

### 15. The 51st budget line is saved and answered with an error

- **Where:** `src/modules/accounting/src/budget.rs:535`, `src/modules/accounting/src/budget.rs:561`
- **What happens:** With 50 lines before it in the list, a new or changed budget line is saved, but the person sees a server error. A second try says that the line exists.
- **Code:**
```
    let listing = list(ctx, Page::default(), Filter::default()).await?;
    listing
        .rows
        .into_iter()
        .find(|line| line.id == id)
        .ok_or_else(|| AppError::internal("action.bad_output"))
```
- **Tried to refute:** The page is the default 50. Changing a line of an archived budget has the same shape, since the default list leaves archived ones out (read only).
- **Fix size:** small: read the one line by its id.
- **Proof:** RUN, fails:
```
line 51 of 51: Err(AppError { code: "action.bad_output", params: {}, field: None, status: 500 })
```
```rust
#[tokio::test]
async fn zz5a_the_fifty_first_budget_line_is_answered() -> Result<()> {
    let world = ready().await?;
    let made = a_budget(&world, "Office", "2026-01-01", "2026-12-31", "warn").await?;
    let page = Page {
        limit: Some(51),
        ..Page::default()
    };
    let accounts = ledger::accounts(&world.handle, page, Default::default()).await?.rows;
    assert_eq!(accounts.len(), 51);
    for (at, account) in accounts.iter().enumerate() {
        let added = watch(&world, &made, &account.code, None, "10").await;
        assert!(added.is_ok(), "line {} of 51: {added:?}", at + 1);
    }
    Ok(())
}
```
- **Confidence:** high

### 16. A receipt total of "1,250" is read as 1.25

- **Where:** `src/modules/expense/src/receipts.rs:40`
- **What happens:** If the reading service answers the total as the text `1,250`, the line is written with 1.25 and marked as read from the receipt.
- **Code:**
```
    match value? {
        serde_json::Value::String(text) => {
            Decimal::from_str_exact(text.trim().replace(',', ".").as_str()).ok()
        }
```
- **Tried to refute:** The test beside it says "A thousands mark is not read as a point", but only covers text with both marks. The prompt asks for a plain number, so this needs a service that does not follow it. The person can correct the line.
- **Fix size:** small: refuse a single comma followed by exactly three digits.
- **Proof:** RUN, fails:
```
assertion `left != right` failed: 1,250 was read as one and a quarter
  left: Some(1.250)
 right: Some(1.250)
```
```rust
#[test]
fn zz5a_a_thousands_comma_is_not_a_decimal_point() {
    let found = xlarge_module_expense::receipts::found_in("{\"gross\": \"1,250\", \"vatRate\": 20}");
    assert_ne!(found.gross, Some(d("1.250")), "1,250 was read as one and a quarter");
}
```
- **Confidence:** medium

### 17. The cost centre search does not find names whose non-English letters differ in case

- **Where:** `src/modules/accounting/src/analytic.rs:243`
- **What happens:** A cost centre named with a capital accented letter is not found when it is typed in lower case, although the name is the same.
- **Code:**
```
    let query = query.to_ascii_lowercase();
    code.to_ascii_lowercase().contains(&query) || name.to_ascii_lowercase().contains(&query)
```
- **Tried to refute:** The latest commit on main fixed this kind of search elsewhere with the shared folding; this one still lowers ASCII only.
- **Fix size:** small: use the shared folding.
- **Proof:** RUN, fails:
```
assertion `left == right` failed: {"rows":[]}
  left: Some(0)
 right: Some(1)
```
```rust
#[tokio::test]
async fn zz5a_the_cost_centre_search_folds_its_letters() -> Result<()> {
    let world = ready().await?;
    analytic::seed(&world.handle).await?;
    let plan = analytic::plans(&world.handle).await?[0].id.clone();
    analytic::add_account(
        &world.ctx,
        serde_json::from_value(json!({ "plan": plan, "code": "S1", "name": "Übersee" }))
            .expect("an account"),
    )
    .await?;
    let found = call(&world, "accounting.analytic_accounts", json!({ "query": "übersee" })).await?;
    assert_eq!(found["rows"].as_array().map(Vec::len), Some(1), "{found}");
    Ok(())
}
```
- **Confidence:** high

### 18. A hand entry on a customer's or supplier's account cannot name them

- **Where:** `src/modules/accounting/surfaces/entries.toml:26`, `src/modules/accounting/src/model.rs:282`
- **What happens:** The entry form has day, description, two accounts and an amount. An entry on 120 or 320 therefore has no partner and is missing from that partner's statement.
- **Code:**
```
    pub debit_account: String,
    pub credit_account: String,
    pub amount: rust_decimal::Decimal,
    #[serde(default)]
    pub partner: Option<String>,
```
- **Tried to refute:** The action accepts a partner; the form has no field for it. The hold form has none either.
- **Fix size:** small: an optional partner picker on the form.
- **Proof:** read only, no test was run: the missing field is plain in the file.
- **Confidence:** high

### 19. Screens show a record id where a name or code is meant

- **Where:** `src/modules/accounting/surfaces/analytic.toml:107`, `src/modules/expense/surfaces/claim.toml:230`, `src/modules/expense/surfaces/claim.toml:233`
- **What happens:** The cost centre table's Plan column, and Card and Invoice on a submitted claim, show an internal id. A draft claim does not show its card at all.
- **Code:**
```
field = "plan"
label = "accounting.field.plan"

  { field = "card", label = "expense.field.card" },
  { field = "reinvoice", label = "expense.field.invoice" },
```
- **Tried to refute:** The rows are built from `record::id(plan)`, `record::id(card)` and `record::id(reinvoice)` (`src/modules/accounting/src/analytic.rs:297`, `src/modules/expense/src/claims.rs:58`, `:61`), and no formatter turns them into names.
- **Fix size:** small: add the code or name to the row and show that.
- **Proof:** read only, no test was run: a display matter that the files show.
- **Confidence:** high

### 20. A receipt cannot be added to an expense line that exists

- **Where:** `src/modules/expense/surfaces/line.toml:63`
- **What happens:** A line saved without its receipt cannot be given one on the screen. The person must delete the line and write it again.
- **Code:**
```
  { field = "file_name", label = "expense.field.receipt" },
```
- **Tried to refute:** The update action takes a `file`, and nothing on the line screen sends it.
- **Fix size:** small: an edit with a file input.
- **Proof:** read only, no test was run: the missing edit is plain in the file.
- **Confidence:** medium

### 21. The unit list shows a stored code for what a unit measures

- **Where:** `src/modules/uom/surfaces/list.toml:50`
- **What happens:** The list shows `mass`, while the unit's own screen shows the translated word.
- **Code:**
```
[[components.columns]]
field = "category"
label = "uom.field.category"
```
- **Tried to refute:** `src/modules/uom/surfaces/unit.toml:39` has `enum_prefix = "uom.category."` and the translations exist.
- **Fix size:** small: the same `enum_prefix` on the column.
- **Proof:** read only, no test was run: a one-line difference between two files.
- **Confidence:** high

## Findings: calibration, manufacturing, qms, repair

All at `main` ded65fa. "RUN" means that the test was run and failed as shown; the tests assert the right behaviour. `tmp5b_two_presses` is a helper beside the tests in `src/modules/manufacturing/tests/company.rs`: a centre `PRESS`, a bill and a step in each of two companies.

### 22. Cancelling an order while a run is open locks its work centre for good

- **Where:** `src/modules/manufacturing/src/actions/definitions.rs:339`, `src/modules/manufacturing/schema.surql:220`, `src/modules/manufacturing/src/floor.rs:427`
- **What happens:** An order in progress can be cancelled while a run of it is still open on a work centre. Stopping that run then also updates the order, and a cancelled order may not change, so the stop is refused with `manufacturing.not_now`. The centre keeps its open run, so no other run can be started there either. Nothing on the screens releases it.
- **Code:**

```rust
out(&making::step(
    &ctx,
    at,
    &["draft", "confirmed", "in_progress"],
    "cancelled",
)
```

- **Tried to refute:** Completing an order asks `run_still_open` first (`src/making/completing.rs:96`), so the case is known there; cancelling asks nothing, and no schema event refuses it. Starting a new run on the centre is refused while `open_run` is set.
- **Fix size:** small: refuse the cancel while a run is open, as completing does (or close the run with it).
- **Proof:** RUN. `src/modules/manufacturing/tests/rules.rs`

```rust
#[tokio::test]
async fn tmp5b_a_cancelled_order_leaves_its_centre_free() -> Result<()> {
    let shop = shop().await?;
    floor::start(
        &shop.owner,
        Starting {
            centre: shop.centre.clone(),
            order: shop.order.clone(),
        },
    )
    .await?;
    let order = making::order_row(&shop.handle, &shop.order).await?;
    // What `manufacturing.cancel` does.
    let cancelled = making::step(
        &shop.owner,
        at(&order),
        &["draft", "confirmed", "in_progress"],
        "cancelled",
    )
    .await;
    if cancelled.is_err() {
        return Ok(()); // refused while a run is open: right too
    }
    let stopped = floor::stop(
        &shop.owner,
        Stopping {
            centre: shop.centre.clone(),
            good: d("1"),
            scrap: Vec::new(),
            scrap_qty: None,
            scrap_reason: None,
        },
    )
    .await;
    assert!(
        stopped.is_ok(),
        "the run of a cancelled order cannot be stopped: {:?}",
        stopped.err().map(|err| err.code)
    );
    Ok(())
}
```

Failing line:

```
rules::tmp5b_a_cancelled_order_leaves_its_centre_free panicked at src/modules/manufacturing/tests/rules.rs:2923:5:
the run of a cancelled order cannot be stopped: Some("manufacturing.not_now")
```

- **Confidence:** high

### 23. Finishing an order with a long team name moves the goods and leaves the order stuck

- **Where:** `src/modules/manufacturing/src/making/completing.rs:295`, `src/modules/manufacturing/schema.surql:188`
- **What happens:** The team is free text and is only checked by the schema (200 characters) in the very last write. By then the parts are used and the goods are on the shelf. The write fails, the order stays in `completing`, and no action takes an order out of that state.
- **Code:**

```rust
.guarded(format!(
    "UPDATE type::record('mfg_order', $id) SET state = 'done',
         scrap = <decimal>$scrap, produced = <decimal>$produced,
         operator = type::record('app_user', $operator), team = $team ?? NONE,
         lot = $lot ?? NONE, materials = <decimal>$materials,
```

- **Tried to refute:** The person, the scrap, the batches and the date are all checked before anything is written; the team is not. `completing` is entered at line 155 and the actions for cancel, start and complete do not accept it.
- **Fix size:** small: check the length before the first write, with a message on the field. The way back from a failed last write is worth a look too.
- **Proof:** RUN. `src/modules/manufacturing/tests/rules.rs`

```rust
#[tokio::test]
async fn tmp5b_a_long_team_does_not_leave_the_order_completing() -> Result<()> {
    let world = ready().await?;
    let order = started(&world, "10").await?;
    let answer = making::complete(
        &world.owner,
        Completing {
            team: Some("x".repeat(201)),
            ..completing(&order, Some("A=B-SOON"), "0")
        },
    )
    .await;
    let now = making::order_row(&world.handle, &order.id).await?;
    let kits = on_the_shelf(&world.handle, "KIT").await?;
    assert_ne!(
        now.state,
        "completing",
        "refused with {:?}, and {kits} goods are on the shelf",
        answer.err().map(|err| err.code)
    );
    Ok(())
}
```

Failing line:

```
rules::tmp5b_a_long_team_does_not_leave_the_order_completing panicked at src/modules/manufacturing/tests/rules.rs:3014:5:
assertion `left != right` failed: refused with Some("db.invalid_value"), and 10 goods are on the shelf
  left: "completing"
 right: "completing"
```

- **Confidence:** high

### 24. The steps of a batch record cannot be recorded or verified from the screen

- **Where:** `src/modules/manufacturing/src/model.rs:914`, `src/modules/manufacturing/src/model.rs:923`, `src/modules/manufacturing/surfaces/batch.toml:57`, `src/modules/manufacturing/surfaces/batch.toml:90`
- **What happens:** A number box sends its value as text (`"1"`). These two `number` fields read a bare `i64`, so both forms answer `action.bad_input` on every press. A batch record therefore cannot be finished from the screen.
- **Code:**

```rust
pub struct RecordedStep {
    pub id: String,
    pub version: i64,
    pub number: i64,
    pub value: Decimal,
}
```

- **Tried to refute:** The other whole numbers of this module that come from a form use `wire::whole` or `wire::optional_whole` (lines 150, 245, 258, 346). The server walk that sends every field of every form skips these two actions, so it does not catch it.
- **Fix size:** small: `#[serde(deserialize_with = "xlarge_platform::wire::whole")]` on both fields.
- **Proof:** RUN. `src/modules/manufacturing/tests/rules.rs`

```rust
#[test]
fn tmp5b_a_batch_step_s_number_is_read_as_a_number_box_sends_it() {
    use xlarge_module_manufacturing::model::{RecordedStep, VerifiedStep};
    let record = xlarge_platform::wire::read::<RecordedStep>(
        json!({ "id": "b", "version": 1, "number": "1", "value": "7.0" }),
    );
    let verify = xlarge_platform::wire::read::<VerifiedStep>(
        json!({ "id": "b", "version": 1, "number": "1" }),
    );
    assert!(
        record.is_ok() && verify.is_ok(),
        "record: {:?}, verify: {:?}",
        record.err().map(|err| (err.code, err.field)),
        verify.err().map(|err| (err.code, err.field))
    );
}
```

Failing line:

```
rules::tmp5b_a_batch_step_s_number_is_read_as_a_number_box_sends_it panicked at src/modules/manufacturing/tests/rules.rs:2992:5:
record: Some(("action.bad_input", Some("number"))), verify: Some(("action.bad_input", Some("number")))
```

- **Confidence:** high

### 25. A work centre is looked up by its code alone, so another company's centre is used

- **Where:** `src/modules/manufacturing/src/making/confirming.rs:85`, `src/modules/manufacturing/src/making/work_centres.rs:63`, `src/modules/manufacturing/src/floor.rs:736`, `src/modules/manufacturing/src/making/ordering.rs:232`
- **What happens:** A centre's code is unique within a company, not within the workspace. For somebody who works in two companies that both have a `PRESS`: confirming an order takes the name and the hourly rate of either one, so the cost of the order is wrong; a step added to a bill by code can point at the other company's centre; and the OEE screen counts one run on both centres. The load screen adds both centres' minutes into one row (read only).
- **Code:**

```rust
let centres = all_centres(handle).await?;
let by_code: HashMap<String, Centre> = centres
    .values()
    .map(|centre| (centre.code.clone(), centre.clone()))
    .collect();
```

- **Tried to refute:** The request handle covers every company of the person, not only the open one; planning narrows it with `only_in`, these do not. No schema event compares the centre's company with the bill's. The cost test gave 99 an hour on an order whose own centre costs 10. Which one wins depends on the order of a map, so a run can also be right by luck.
- **Fix size:** medium: look centres up within the order's or bill's company, and compare runs and load by the centre's id.
- **Proof:** RUN. `src/modules/manufacturing/tests/company.rs`

```rust
#[tokio::test]
async fn tmp5b_an_order_is_costed_at_its_own_company_s_centre() -> Result<()> {
    let world = ready().await?;
    let made = tmp5b_two_presses(&world).await?;
    let mut seen = Vec::new();
    let mut wanted = Vec::new();
    for (company, _, bill, rate) in &made {
        let order = making::make(
            &world.multi,
            serde_json::from_value(json!({ "bill": bill, "qty": "1" })).expect("an order"),
        )
        .await?;
        let order = making::confirm(
            &world.multi,
            At {
                id: order.id,
                version: order.version,
            },
        )
        .await?;
        assert_eq!(&order.company, company);
        seen.push((order.copied_steps[0].centre_name.clone(), order.copied_steps[0].rate));
        wanted.push((format!("Press of {company}"), *rate));
    }
    assert_eq!(seen, wanted);
    Ok(())
}
```

Failing line:

```
company::tmp5b_an_order_is_costed_at_its_own_company_s_centre panicked at src/modules/manufacturing/tests/company.rs:594:5:
assertion `left == right` failed
  left: [("Press of south", 99), ("Press of south", 99)]
 right: [("Press of the", 10), ("Press of south", 99)]
```

- **Proof:** RUN. `src/modules/manufacturing/tests/company.rs`

```rust
#[tokio::test]
async fn tmp5b_a_step_added_by_code_is_at_the_bill_s_company_s_centre() -> Result<()> {
    let world = ready().await?;
    let made = tmp5b_two_presses(&world).await?;
    let mut seen = Vec::new();
    for (company, _, bill, _) in &made {
        let row = making::bill_row(&world.handle, bill).await?;
        making::add_step(
            world.multi.handle(),
            serde_json::from_value(json!({
                "id": bill, "version": row.version, "name": "Again", "centre": "PRESS", "minutes": "1"
            }))
            .expect("a step"),
        )
        .await?;
        let mut response = world
            .handle
            .conn()
            .query("SELECT VALUE record::id(steps[1].centre.company) FROM type::record('mfg_bill', $id)")
            .bind(("id", bill.clone()))
            .await
            .map_err(AppError::from)?;
        let of: Vec<String> = response.take(0).map_err(AppError::from)?;
        seen.push((company.clone(), of[0].clone()));
    }
    assert_eq!(
        seen,
        vec![
            ("the".to_string(), "the".to_string()),
            ("south".to_string(), "south".to_string())
        ],
        "(bill's company, centre's company)"
    );
    Ok(())
}
```

Failing line:

```
company::tmp5b_a_step_added_by_code_is_at_the_bill_s_company_s_centre panicked at src/modules/manufacturing/tests/company.rs:623:5:
assertion `left == right` failed: (bill's company, centre's company)
  left: [("the", "the"), ("south", "the")]
 right: [("the", "the"), ("south", "south")]
```

- **Proof:** RUN. `src/modules/manufacturing/tests/company.rs`

```rust
#[tokio::test]
async fn tmp5b_oee_counts_a_run_on_its_own_centre_only() -> Result<()> {
    use xlarge_module_manufacturing::floor;
    use xlarge_module_manufacturing::model::{Starting, Stopping};
    let world = ready().await?;
    let made = tmp5b_two_presses(&world).await?;
    let (_, centre, bill, _) = &made[1];
    let who = &world.b;
    let order = making::make(
        who,
        serde_json::from_value(json!({ "bill": bill, "qty": "10" })).expect("an order"),
    )
    .await?;
    let order = making::confirm(who, At { id: order.id, version: order.version }).await?;
    let order = making::step(
        who,
        At { id: order.id, version: order.version },
        &["confirmed"],
        "in_progress",
    )
    .await?;
    floor::start(
        who,
        Starting {
            centre: centre.clone(),
            order: order.id.clone(),
        },
    )
    .await?;
    floor::stop(
        who,
        Stopping {
            centre: centre.clone(),
            good: Decimal::from(7),
            scrap: Vec::new(),
            scrap_qty: None,
            scrap_reason: None,
        },
    )
    .await?;
    let oee = floor::oee(&world.multi, None, None).await?;
    let counted: Vec<(String, Decimal)> = oee
        .rows
        .iter()
        .filter(|row| row.good > Decimal::ZERO)
        .map(|row| (row.name.clone(), row.good))
        .collect();
    assert_eq!(counted, vec![("Press of south".to_string(), Decimal::from(7))]);
    Ok(())
}
```

Failing line:

```
company::tmp5b_oee_counts_a_run_on_its_own_centre_only panicked at src/modules/manufacturing/tests/company.rs:681:5:
assertion `left == right` failed
  left: [("Press of the", 7), ("Press of south", 7)]
 right: [("Press of south", 7)]
```

- **Confidence:** high

### 26. A calibration certificate is recorded on another company's instrument with the same code

- **Where:** `src/modules/calibration/src/actions.rs:69`, `src/modules/equipment/src/published.rs:37`, `src/modules/calibration/surfaces/record_form.toml:25`
- **What happens:** An instrument's code is unique within a company. The record and enrol forms send only the code, and the lookup takes the first match among all the companies of the person. Working in the second company, a certificate for its `SAME-1` was filed on the first company's `SAME-1`: one instrument gets a due date it did not earn and the other stays overdue.
- **Code:**

```rust
.query(format!(
    "SELECT {REF_FIELDS} FROM equipment WHERE code_key = fn::fold_key($code) {} ORDER BY id LIMIT 1",
    READ_AND
))
.bind(("code", code.trim().to_string()))
```

- **Tried to refute:** The index is `FIELDS company, code_key UNIQUE` (`equipment/schema.surql:26`), so the case is allowed. The company open at the time makes no difference to the lookup. It needs a person who belongs to both companies.
- **Fix size:** small to medium: let the forms send the id, or look the code up within the company that is open first.
- **Proof:** RUN. `src/modules/calibration/tests/company.rs`

```rust
/// Somebody of both companies, working in south, records the certificate of
/// south's instrument by the code the form sends, which both companies use.
#[tokio::test]
async fn tmp5b_a_certificate_goes_to_the_instrument_of_the_company_open() -> Result<()> {
    let world = ready().await?;
    let mut programmes = Vec::new();
    for who in [&world.first, &world.south] {
        world
            .registry
            .call(who, "equipment.create", json!({"code": "SAME-1", "name": "Balance"}))
            .await?;
        let programme = world
            .registry
            .call(who, "calibration.enrol", json!({"equipment": "SAME-1", "intervalDays": 365}))
            .await?;
        programmes.push(programme["id"].as_str().expect("an id").to_string());
    }
    let grant = identity::sign_in(&world.handle, "the-south@acme.test", PASSWORD).await?;
    let open = async || Ctx::open(&world.db, &world.store, "acme", &grant.token).await;
    let both = open().await?;
    let session = both.principal().session.clone().expect("a session");
    identity::set_current_company(&world.handle, &session, &both.principal().user, "south").await?;
    let both = open().await?;
    let mut wrong = Vec::new();
    let recorded = world
        .registry
        .call(
            &both,
            "calibration.record",
            json!({"equipment": "SAME-1", "calibratedOn": "2026-10-02", "outcome": "pass"}),
        )
        .await?;
    if recorded["calibration"].as_str() != Some(programmes[1].as_str()) {
        wrong.push(format!(
            "recorded on {}, south's is {} and the first's {}",
            recorded["calibration"], programmes[1], programmes[0]
        ));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}
```

Failing line:

```
company::tmp5b_a_certificate_goes_to_the_instrument_of_the_company_open panicked at src/modules/calibration/tests/company.rs:648:5:
recorded on "01MB4C4QSCCVY9YW4RD4BHKCSB", south's is 01MB4C4R767B6JGTFNN9X89VMK and the first's 01MB4C4QSCCVY9YW4RD4BHKCSB
```

- **Confidence:** high

### 27. A batch's tree and taking an order apart mix two companies' orders of the same number

- **Where:** `src/modules/manufacturing/src/making/genealogy.rs:101`, `src/modules/manufacturing/src/making/unbuilding.rs:23`, `src/modules/stock/src/published/trace.rs:38`
- **What happens:** Order numbers run per company, so both companies have a `URT-2026-0001`. What an order used is asked of stock by that number alone. For somebody of both companies the tree of a batch lists the other company's batches as its components, and taking the order apart is refused with `manufacturing.unbuild_lots`, because two batches of one part are found.
- **Code:**

```rust
"SELECT product.sku AS sku, lot.code AS code FROM stock_move
 WHERE reference = $reference AND location.kind = 'production' AND qty > 0dec
     AND lot != NONE {READ_AND}
 ORDER BY sku, code",
```

- **Tried to refute:** The query does filter by company, but by every company the person has. Neither caller narrows the handle to the order's company. The test uses one order in each company and different batch codes. The second company needs a production place of its own before it can complete an order (see Dropped), so the test gives it one.
- **Fix size:** small: call `used_under` with a handle narrowed to the order's company; `made_by` and `made_under` need the same care.
- **Proof:** RUN. `src/modules/manufacturing/tests/company.rs`

```rust
#[tokio::test]
async fn tmp5b_a_batch_s_tree_and_unbuild_stay_in_the_order_s_company() -> Result<()> {
    let world = ready().await?;
    let made = tmp5b_two_presses(&world).await?;
    // Using and making goods writes to the books, so the ledger is there.
    xlarge_module_tax::migrate(&world.handle).await?;
    xlarge_module_tax::actions::seed(&world.handle).await?;
    xlarge_module_currency::migrate(&world.handle).await?;
    xlarge_module_currency::actions::seed(&world.handle).await?;
    xlarge_module_sales::migrate(&world.handle).await?;
    xlarge_module_sales::extend(&world.handle).await?;
    xlarge_module_stock::extend(&world.handle).await?;
    xlarge_module_invoice::migrate(&world.handle).await?;
    xlarge_module_invoice::extend(&world.handle).await?;
    xlarge_module_accounting::migrate(&world.handle).await?;
    xlarge_module_accounting::extend(&world.handle).await?;
    xlarge_module_accounting::ledger::seed(&world.handle).await?;
    xlarge_module_accounting::posting::seed(&world.handle).await?;
    world
        .handle
        .conn()
        .query("UPDATE mfg_bill SET steps = [], version = version + 1")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    for sku in ["WIDGET", "PART"] {
        xlarge_module_stock::actions::keep_in_batches(
            &world.handle,
            xlarge_module_stock::model::KeepingInBatches {
                sku: sku.into(),
                batches: true,
            },
        )
        .await
        .inspect_err(|err| eprintln!("step 1: {}", err.code))?;
    }
    // South needs a production place of its own: the shared one is not found
    // for it, which is stock's matter and not this test's.
    xlarge_module_stock::actions::add_location(
        world.b.handle(),
        serde_json::from_value(json!({
            "code": "SOUTH-PRODUCTION", "name": "Production of south", "kind": "production",
            "issuesToWork": true
        }))
        .expect("a place"),
    )
    .await
    .inspect_err(|err| eprintln!("place: {} {:?}", err.code, err.field))?;
    let mut done = Vec::new();
    for (who, (company, _, bill, _), shelf) in [
        (&world.a, &made[0], "STOCK"),
        (&world.b, &made[1], "SOUTH-STOCK"),
    ] {
        xlarge_module_stock::published::receive(
            who.handle(),
            who.actor(),
            xlarge_module_stock::published::Receiving {
                sku: "PART".into(),
                lot: Some(format!("P-{company}")),
                produced_on: None,
                expires_on: None,
                to: shelf.into(),
                qty: Decimal::from(5),
                unit: None,
                value: Decimal::from(5),
                reference: "R-1".into(),
                rate: None,
                variant: None,
            },
            "2026-12-01",
        )
        .await
        .inspect_err(|err| eprintln!("step 2: {}", err.code))?;
        let order = making::make(
            who,
            serde_json::from_value(json!({ "bill": bill, "qty": "1", "shelf": shelf }))
                .expect("an order"),
        )
        .await
        .inspect_err(|err| eprintln!("step 3: {}", err.code))?;
        let order = making::confirm(who, At { id: order.id, version: order.version }).await?;
        let order = making::step(
            who,
            At { id: order.id, version: order.version },
            &["confirmed"],
            "in_progress",
        )
        .await
        .inspect_err(|err| eprintln!("step 4: {}", err.code))?;
        let order = making::complete(
            who,
            Completing {
                id: order.id.clone(),
                version: order.version,
                picks: Some(format!("PART=P-{company}")),
                lot: Some(format!("W-{company}")),
                ..Default::default()
            },
        )
        .await
        .inspect_err(|err| eprintln!("step 5: {}", err.code))?;
        done.push(order.row);
    }
    assert_eq!(done[0].code, done[1].code, "a number is one per company");
    let (tree, _) = making::made_from(
        world.multi.handle(),
        &xlarge_module_stock::published::LotRef {
            sku: "WIDGET".into(),
            code: "W-the".into(),
        },
    )
    .await
    .inspect_err(|err| eprintln!("step 6: {}", err.code))?;
    let lots: Vec<String> = tree.iter().map(|line| line.lot.clone()).collect();
    let apart = making::unbuild(
        &world.multi,
        At {
            id: done[0].id.clone(),
            version: done[0].version,
        },
    )
    .await;
    assert!(
        lots == vec!["P-the".to_string()] && apart.is_ok(),
        "W-the was made from {lots:?}; taking it apart: {:?}",
        apart.err().map(|err| err.code)
    );
    Ok(())
}
```

Failing line:

```
company::tmp5b_a_batch_s_tree_and_unbuild_stay_in_the_order_s_company panicked at src/modules/manufacturing/tests/company.rs:808:5:
W-the was made from ["P-the", "P-south"]; taking it apart: Some("manufacturing.unbuild_lots")
```

- **Confidence:** high

### 28. One product with two active bills stops planning for every product

- **Where:** `src/modules/manufacturing/src/planning.rs:76`, `src/modules/manufacturing/src/planning.rs:117`
- **What happens:** Planning asks for the bill of each product in a loop and passes the `two_bills` refusal on. One product with a second active bill is enough: the planning list, the suggestions, saving a setting and converting all answer that error, for all products. The message does not name the product.
- **Code:**

```rust
let mut out = Vec::new();
for level in xlarge_module_stock::published::plan_levels(handle, None).await? {
    let found = settings.iter().find(|one| one.product == level.product);
    let has_bill = bill_of(handle, &level.product).await?.is_some();
    let source = found
```

- **Tried to refute:** A second active bill is allowed; confirming handles it for the one component concerned. Only converting that product needs to choose a bill. In the loop only whether there is a bill is used.
- **Fix size:** small: in the loop treat two bills as "has a bill" and keep the refusal in `convert`.
- **Proof:** RUN. `src/modules/manufacturing/tests/rules.rs`

```rust
#[tokio::test]
async fn tmp5b_one_product_with_two_bills_does_not_stop_planning() -> Result<()> {
    use xlarge_module_manufacturing::planning;
    let (world, owner) = planning().await?;
    product(&world.handle, "GLOVE", "PCS", false).await?;
    reorder_at(&world.handle, "GLOVE", "10").await?;
    reorder_at(&world.handle, "KIT", "10").await?;
    making::add_bill(
        &world.handle,
        serde_json::from_value(json!({ "product": "KIT", "name": "Kit, second way" }))
            .expect("a bill"),
    )
    .await?;
    let found = planning::suggestions(&owner).await;
    match found {
        Ok(all) => assert!(all.iter().any(|one| one.plan.sku == "GLOVE")),
        Err(err) => panic!("GLOVE is not planned because KIT has two bills: {}", err.code),
    }
    Ok(())
}
```

Failing line:

```
rules::tmp5b_one_product_with_two_bills_does_not_stop_planning panicked at src/modules/manufacturing/tests/rules.rs:3039:21:
GLOVE is not planned because KIT has two bills: manufacturing.two_bills
```

- **Confidence:** high

### 29. A sale of a kit ignores how many kits the bill yields

- **Where:** `src/modules/manufacturing/src/making/confirming.rs:266`, `src/modules/manufacturing/src/making/confirming.rs:190`
- **What happens:** The parts of a phantom bill are handed to stock as they stand on the bill. An order divides them by the bill's `yields`. A kit whose bill makes ten from twenty bolts takes two bolts a kit in an order and twenty in a sale.
- **Code:**

```rust
.map(|part| xlarge_module_stock::published::KitPart {
    component: part.product,
    sku: part.sku,
    name: part.name,
    qty: part.qty,
})
```

- **Tried to refute:** Stock keeps no yield next to the kit's parts, so nothing divides later. The scrap percentage is left out in the same way (read only). No screen offers the phantom kind today, so such a bill comes in through the API; bills that yield 1 are right.
- **Fix size:** small: divide by `bill.yields` (and add the scrap) where the kit is remembered.
- **Proof:** RUN. `src/modules/manufacturing/tests/kits.rs`

```rust
#[tokio::test]
async fn tmp5b_a_kit_that_yields_ten_ships_a_tenth_of_its_parts() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db).await?;
    let owner = person(&db, "acme", "owner@example.com").await?;
    let kit_id = product(&handle, "KIT").await?;
    product(&handle, "BOLT").await?;
    product(&handle, "BOX").await?;
    let kit = making::add_bill(
        &handle,
        serde_json::from_value(
            json!({ "product": "KIT", "name": "KIT", "kind": "phantom", "yields": "10" }),
        )
        .expect("a bill"),
    )
    .await?;
    part(&handle, &kit.id, kit.version, "BOLT", "20").await?;
    let boxed = bill(&handle, "BOX", "normal").await?;
    let boxed = part(&handle, &boxed.id, boxed.version, "KIT", "1").await?;
    let order = making::make(
        &owner,
        serde_json::from_value(json!({ "bill": boxed.row.id, "qty": "1" })).expect("an order"),
    )
    .await?;
    let order = making::confirm(&owner, at(&order)).await?;
    assert_eq!(copied(&order, "BOLT"), d("2"), "an order takes two a kit");
    let stored = xlarge_module_stock::published::kit_components(&handle, &kit_id).await?;
    assert_eq!(stored[0].qty, d("2"), "a sale takes two a kit too");
    Ok(())
}
```

Failing line:

```
kits::tmp5b_a_kit_that_yields_ten_ships_a_tenth_of_its_parts panicked at src/modules/manufacturing/tests/kits.rs:393:5:
assertion `left == right` failed: a sale takes two a kit too
  left: 20
 right: 2
```

- **Confidence:** high

### 30. A bill that does not divide evenly asks for a hair more than there is

- **Where:** `src/modules/manufacturing/src/making/confirming.rs:68`, `src/modules/manufacturing/src/making/confirming.rs:198`, `src/modules/manufacturing/src/making/drafts.rs:133`
- **What happens:** The order quantity is divided by the yield first and multiplied by the part afterwards, with no rounding. With a yield of 3 and 3 parts, an order for 5 needs 5.0000000000000000000000000001 parts. With exactly 5 on the shelf it cannot be completed, and the refusal shows no difference a person could see.
- **Code:**

```rust
let scale = order.qty / bill.yields;
let parts = leaf_parts(handle, &bill.parts, scale).await?;
```

- **Tried to refute:** `normalize` only drops trailing zeros. The subcontracting module multiplies first and rounds to four places for the same sum. The by-products (line 76) and the step minutes (line 92) are worked out in the same way.
- **Fix size:** small: multiply before dividing and round to the places a quantity has.
- **Proof:** RUN. `src/modules/manufacturing/tests/rules.rs`

```rust
#[tokio::test]
async fn tmp5b_an_order_takes_whole_pieces_where_the_bill_does() -> Result<()> {
    let world = ready().await?;
    product(&world.handle, "TRAY", "PCS", false).await?;
    let bill = making::add_bill(
        &world.handle,
        serde_json::from_value(json!({ "product": "TRAY", "name": "Tray", "yields": "3" }))
            .expect("a bill"),
    )
    .await?;
    let bill = making::add_part(
        &world.handle,
        serde_json::from_value(
            json!({ "id": bill.id, "version": bill.version, "product": "B", "qty": "3" }),
        )
        .expect("a part"),
    )
    .await?;
    // Three of B make three trays; five trays take five of B, and five are there.
    let order = making::make(
        &world.owner,
        serde_json::from_value(json!({ "bill": bill.row.id, "qty": "5" })).expect("an order"),
    )
    .await?;
    let order = making::confirm(&world.owner, at(&order)).await?;
    let copied = order.copied_parts[0].qty;
    let order = making::step(&world.owner, at(&order), &["confirmed"], "in_progress").await?;
    let done = making::complete(&world.owner, completing(&order, None, "0")).await;
    assert!(
        copied == d("5") && done.is_ok(),
        "copied {copied}, completing: {:?}",
        done.err().map(|err| err.code)
    );
    Ok(())
}
```

Failing line:

```
rules::tmp5b_an_order_takes_whole_pieces_where_the_bill_does panicked at src/modules/manufacturing/tests/rules.rs:3072:5:
copied 5.0000000000000000000000000001, completing: Some("stock.would_go_negative")
```

- **Confidence:** high

### 31. Scrap typed without a reason is dropped without a word

- **Where:** `src/modules/manufacturing/src/floor.rs:401`, `src/modules/manufacturing/surfaces/floor.toml:81`
- **What happens:** When a run is stopped with a scrap count but no reason, the count is thrown away and the stop is answered as saved. The order's scrap, the OEE and the list of causes are all too good. A run cannot be corrected afterwards.
- **Code:**

```rust
if let (Some(qty), Some(reason)) = (input.scrap_qty, tidy(input.scrap_reason.clone())) {
    lines.push(Scrapped { reason, qty });
}
```

- **Tried to refute:** The reason field on the form has no required check and no text says that the count depends on it. A reason with no count is dropped in the same place.
- **Fix size:** small: refuse a count without a reason, on the reason field.
- **Proof:** RUN. `src/modules/manufacturing/tests/rules.rs`

```rust
#[tokio::test]
async fn tmp5b_scrap_without_a_reason_is_not_dropped() -> Result<()> {
    let shop = shop().await?;
    floor::start(
        &shop.owner,
        Starting {
            centre: shop.centre.clone(),
            order: shop.order.clone(),
        },
    )
    .await?;
    let stopped = floor::stop(
        &shop.owner,
        Stopping {
            centre: shop.centre.clone(),
            good: d("95"),
            scrap: Vec::new(),
            scrap_qty: Some(d("5")),
            scrap_reason: None,
        },
    )
    .await;
    if stopped.is_ok() {
        let order = making::order_row(&shop.handle, &shop.order).await?;
        assert_eq!(order.runs_scrap, d("5"), "five typed as scrap, answered as saved");
    }
    Ok(())
}
```

Failing line:

```
rules::tmp5b_scrap_without_a_reason_is_not_dropped panicked at src/modules/manufacturing/tests/rules.rs:2955:9:
assertion `left == right` failed: five typed as scrap, answered as saved
  left: 0
 right: 5
```

- **Confidence:** high

### 32. Merging two drafts asks for a number and wants an id

- **Where:** `src/modules/manufacturing/src/making/drafts.rs:70`, `src/modules/manufacturing/surfaces/order.toml:209`
- **What happens:** The form is a text box whose example is an order number such as `URT-2026-0002`. The code reads the value as the record's id, so the number a person sees everywhere is answered with "no such order". No screen shows the id as something to copy.
- **Code:**

```toml
field = "other"
label = "manufacturing.field.other_order"
input = "text"
example = "manufacturing.example.order"
checks = ["required"]
```

- **Tried to refute:** `order_row` looks up by id only, and nothing turns a number into an id before it.
- **Fix size:** small: make the field a record picker of drafts, or look the number up within the order's company.
- **Proof:** RUN. `src/modules/manufacturing/tests/rules.rs`

```rust
#[tokio::test]
async fn tmp5b_the_other_order_is_named_as_the_form_shows() -> Result<()> {
    let world = ready().await?;
    let one = an_order(&world, "8").await?;
    let two = an_order(&world, "12").await?;
    let merged = making::merge(
        &world.owner,
        MergeWith {
            id: one.id.clone(),
            version: one.version,
            other: two.code.clone(),
        },
    )
    .await;
    assert!(
        merged.is_ok(),
        "{}: {:?}",
        two.code,
        merged.err().map(|err| err.code)
    );
    Ok(())
}
```

Failing line:

```
rules::tmp5b_the_other_order_is_named_as_the_form_shows panicked at src/modules/manufacturing/tests/rules.rs:2974:5:
URT-2026-0002: Some("manufacturing.no_such_order")
```

- **Confidence:** high

### 33. Planning proposes to make a kit that can never be confirmed

- **Where:** `src/modules/manufacturing/src/planning.rs:65`, `src/modules/manufacturing/src/planning.rs:117`
- **What happens:** Planning counts any active bill, a phantom one too, as a reason to make the product. Converting the suggestion creates an order, and confirming it is refused with `manufacturing.kit_is_not_made`. The draft stays, and its need is counted as covered.
- **Code:**

```rust
.query(format!(
    "SELECT VALUE record::id(id) FROM mfg_bill
         WHERE product = type::record('product', $product) AND active = true {READ_AND}
```

- **Tried to refute:** Confirming tells the two kinds of bill apart; `bill_of` does not read the kind. As above, a phantom bill can only be made through the API today.
- **Fix size:** small: leave phantom bills out of `bill_of`.
- **Proof:** RUN. `src/modules/manufacturing/tests/kits.rs`

```rust
#[tokio::test]
async fn tmp5b_a_kit_is_not_planned_as_made() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db).await?;
    let owner = person(&db, "acme", "owner@example.com").await?;
    let kit_id = product(&handle, "KIT").await?;
    product(&handle, "BOLT").await?;
    let kit = bill(&handle, "KIT", "phantom").await?;
    part(&handle, &kit.id, kit.version, "BOLT", "2").await?;
    xlarge_module_stock::levels::set_item(
        &handle,
        serde_json::from_value(json!({ "id": kit_id, "reorderPoint": "10" })).expect("a setting"),
    )
    .await?;
    let converted = xlarge_module_manufacturing::planning::convert(&owner, "KIT").await?;
    assert_eq!(converted.kind, "order");
    let made = making::orders(
        &handle,
        xlarge_platform::page::Page::default(),
        Default::default(),
    )
    .await?;
    let confirmed = making::confirm(&owner, at(&made.rows[0])).await;
    assert!(
        confirmed.is_ok(),
        "planning made {} and it cannot be confirmed: {:?}",
        converted.code,
        confirmed.err().map(|err| err.code)
    );
    Ok(())
}
```

Failing line:

```
kits::tmp5b_a_kit_is_not_planned_as_made panicked at src/modules/manufacturing/tests/kits.rs:420:5:
planning made URT-2026-0001 and it cannot be confirmed: Some("manufacturing.kit_is_not_made")
```

- **Confidence:** high for the behaviour; low for how often it is met

### 34. Bill 501 is not seen by the supply of a sale or by the subcontracting picker

- **Where:** `src/modules/manufacturing/src/published.rs:57`, `src/apps/server/src/fulfil_port.rs:102`, `src/modules/subcontracting/src/orders.rs:183`
- **What happens:** `active_bills` stops at 500 by name and says nothing. The port that makes to order for a sale looks for its product in that list; past 500 it finds none and answers "nothing made" with no error. The subcontracting picker searches the same cut list, so typing the exact name does not find the bill either.
- **Code:**

```rust
FROM mfg_bill WHERE active = true {READ_AND} ORDER BY name LIMIT 500"
```

- **Tried to refute:** The recall module was already moved to `active_bills_of`, which reads by product; these two callers were left. The test covers the published function; what the two callers do with the answer was read, not run.
- **Fix size:** small: `active_bills_of` in the port, and a paged search for the picker.
- **Proof:** RUN. `src/modules/manufacturing/tests/company.rs`

```rust
/// Five hundred and one products with a bill, by name; the last one's is asked
/// for the way a sale's supply port asks.
#[tokio::test]
async fn tmp5b_the_five_hundred_and_first_bill_is_found() -> Result<()> {
    let world = ready().await?;
    xlarge_module_products::actions::create(
        &world.handle,
        serde_json::from_value(json!({ "sku": "ZEBRA", "name": "Zebra", "unit": "PCS" }))
            .expect("a product"),
    )
    .await?;
    world
        .handle
        .conn()
        .query(
            "LET $widget = (SELECT VALUE id FROM product WHERE sku = 'WIDGET')[0];
             LET $zebra = (SELECT VALUE id FROM product WHERE sku = 'ZEBRA')[0];
             FOR $n IN 1..=500 { CREATE mfg_bill SET product = $widget, name = 'Bill ' + <string> $n; };
             CREATE mfg_bill SET product = $zebra, name = 'Zebra';",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let bills = xlarge_module_manufacturing::published::active_bills(&world.handle).await?;
    assert!(
        bills.iter().any(|bill| bill.sku == "ZEBRA"),
        "{} bills answered, ZEBRA's not among them",
        bills.len()
    );
    Ok(())
}
```

Failing line:

```
company::tmp5b_the_five_hundred_and_first_bill_is_found panicked at src/modules/manufacturing/tests/company.rs:801:5:
500 bills answered, ZEBRA's not among them
```

- **Confidence:** high

### 35. A serial typed in small letters loses its warranty

- **Where:** `src/modules/repair/src/orders.rs:383`, `src/modules/repair/src/orders.rs:309`, `src/modules/stock/src/published/trace.rs:88`
- **What happens:** Opening a repair accepts a batch or serial whatever its case and keeps it as typed. The warranty and the list of repairs on the serial's own screen compare it exactly. A repair opened for `sn-1` when the unit is `SN-1` shows no warranty, so its parts are charged to the customer, and the serial's screen does not list it.
- **Code:**

```rust
let of = xlarge_module_stock::published::products_of_lot(handle, &code).await?;
if of.iter().any(|product| product.eq_ignore_ascii_case(sku)) {
    Ok(Some(code))
} else if of.is_empty() {
```

- **Tried to refute:** The check that accepts it folds case, so the wrong spelling is let in rather than refused. Nothing rewrites it to the stored code later.
- **Fix size:** small: keep the code as stock spells it when the repair is opened.
- **Proof:** RUN. `src/modules/repair/tests/rules.rs`

```rust
#[tokio::test]
async fn tmp5b_a_serial_typed_in_small_letters_has_its_warranty() -> Result<()> {
    let world = ready().await?;
    let order = orders::open(
        &world.owner,
        serde_json::from_value(json!({
            "product": "PUMP", "lot": "sn-1", "partner": world.partner, "description": "Leaks"
        }))
        .expect("an order"),
    )
    .await?;
    let shown = orders::order(&world.owner, &order.id).await?;
    let listed = orders::of_lot(&world.handle, "sn1", Page::default()).await?;
    assert!(
        shown.warranty.is_some() && listed["any"] == json!(true),
        "kept as {:?}, warranty {:?}, on the serial's screen: {}",
        order.lot,
        shown.warranty,
        listed["any"]
    );
    Ok(())
}
```

Failing line:

```
rules::tmp5b_a_serial_typed_in_small_letters_has_its_warranty panicked at src/modules/repair/tests/rules.rs:742:5:
kept as Some("sn-1"), warranty None, on the serial's screen: false
```

- **Confidence:** high

### 36. A product received for repair cannot be given back once the repair is cancelled

- **Where:** `src/modules/repair/src/customer.rs:405`, `src/modules/repair/src/customer.rs:392`
- **What happens:** Receiving puts the customer's unit on the shelf. If the repair is then cancelled, giving it back is refused with `repair.cancelled`. The unit stays in stock as if it were ours. The example of a cancel reason is that the customer took it back.
- **Code:**

```rust
if kept.returned {
    return Ok(goods_of(kept));
}
not_cancelled(&order.state)?;
```

- **Tried to refute:** Cancelling does not check or return the unit, and a cancelled repair cannot be opened again. An existing test pins that a cancelled repair refuses new work, but none covers a unit already received. Receiving and returning have no buttons yet; they are called through the API.
- **Fix size:** small: allow the return of a received unit after a cancel.
- **Proof:** RUN. `src/modules/repair/tests/customer.rs`

```rust
#[tokio::test]
async fn tmp5b_a_received_product_goes_back_after_a_cancel() -> Result<()> {
    let world = ready().await?;
    let order = an_order(&world).await?;
    customer::receive(&world.owner, at(&order)).await?;
    assert_eq!(on_hand(&world.handle, "UNIT").await?, d("1"));
    let cancelled = orders::cancel(
        &world.owner,
        serde_json::from_value(json!({
            "id": order.id, "version": order.version, "reason": "The customer took it back"
        }))
        .expect("a cancel"),
    )
    .await;
    let Ok(cancelled) = cancelled else {
        return Ok(()); // refused until the product went back: right too
    };
    let back = customer::return_product(&world.owner, at(&cancelled)).await;
    assert!(
        back.is_ok(),
        "the customer's unit stays in stock ({}): {:?}",
        on_hand(&world.handle, "UNIT").await?,
        back.err().map(|err| err.code)
    );
    Ok(())
}
```

Failing line:

```
customer::tmp5b_a_received_product_goes_back_after_a_cancel panicked at src/modules/repair/tests/customer.rs:397:5:
the customer's unit stays in stock (1): Some("repair.cancelled")
```

- **Confidence:** high

### 37. A repair opened without a customer can never get one

- **Where:** `src/modules/repair/src/model.rs:153`, `src/modules/repair/src/orders.rs:849`, `src/modules/repair/src/customer.rs:135`
- **What happens:** The customer is optional when a repair is opened. Quoting and invoicing then say "Name the customer before quoting." and "Name the customer before invoicing.", but no action or form can set it afterwards. The finished repair can never be invoiced.
- **Code:**

```rust
pub struct OrderChange {
    pub id: String,
    pub version: i64,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "xlarge_platform::wire::optional_whole")]
```

- **Tried to refute:** The change takes a description, a priority and a reference; any other field is refused. No other statement in the module writes `partner` after the order is created.
- **Fix size:** small to medium: let the change take a customer until the repair is invoiced, and add the field to the form.
- **Proof:** RUN. `src/modules/repair/tests/rules.rs`

```rust
#[tokio::test]
async fn tmp5b_a_customer_can_be_named_before_invoicing() -> Result<()> {
    let world = ready().await?;
    let order = orders::open(
        &world.owner,
        serde_json::from_value(json!({ "product": "PUMP", "description": "Leaks" }))
            .expect("an order without a customer"),
    )
    .await?;
    let change = xlarge_platform::wire::read::<xlarge_module_repair::model::OrderChange>(
        json!({ "id": order.id, "version": order.version, "partner": world.partner }),
    );
    assert!(
        change.is_ok(),
        "no action takes the customer: {:?}",
        change.err().map(|err| (err.code, err.field))
    );
    Ok(())
}
```

Failing line:

```
rules::tmp5b_a_customer_can_be_named_before_invoicing panicked at src/modules/repair/tests/rules.rs:764:5:
no action takes the customer: Some(("action.bad_input", Some("partner")))
```

- **Confidence:** high

### 38. Receiving a unit twice at the same moment puts two in stock

- **Where:** `src/modules/repair/src/customer.rs:341`, `src/modules/repair/src/customer.rs:348`
- **What happens:** Whether the unit was received is read first, the stock move is made, and only then is it marked as received. Two calls at once both pass the check and both move the stock.
- **Code:**

```rust
if let Some(kept) = kept_goods(handle, &order.id).await?
    && kept.received
{
    return Ok(goods_of(kept));
}
not_cancelled(&order.state)?;
```

- **Tried to refute:** The order's version is compared but not changed by receiving, so it stops nothing. Giving the unit back is written in the same way (read only).
- **Fix size:** small to medium: mark the row first in a guarded write, or do both in one transaction.
- **Proof:** RUN. `src/modules/repair/tests/customer.rs`

```rust
#[tokio::test]
async fn tmp5b_two_receipts_at_once_are_one() -> Result<()> {
    let world = ready().await?;
    let order = an_order(&world).await?;
    let (one, two) = tokio::join!(
        customer::receive(&world.owner, at(&order)),
        customer::receive(&world.owner, at(&order))
    );
    let _ = (one, two);
    assert_eq!(on_hand(&world.handle, "UNIT").await?, d("1"));
    Ok(())
}
```

Failing line:

```
customer::tmp5b_two_receipts_at_once_are_one panicked at src/modules/repair/tests/customer.rs:415:5:
assertion `left == right` failed
  left: 2
 right: 1
```

- **Confidence:** high

### 39. A planning suggestion pressed twice at once makes two orders

- **Where:** `src/modules/manufacturing/src/planning.rs:264`
- **What happens:** Converting reads the suggestion and then makes an order for it, with nothing between the two that a second press would trip over. Two presses, or two planners, at the same moment make the whole quantity twice.
- **Code:**

```rust
pub async fn convert(ctx: &Ctx, product: &str) -> Result<Converted> {
    let found = suggested(ctx, product).await?;
    if found.plan.source == "make" {
```

- **Tried to refute:** A press after the first has finished is right, since the draft counts as on order. Only two at the same time do it.
- **Fix size:** medium: a guarded mark on the product's planning row, or a key taken from what was suggested.
- **Proof:** RUN. `src/modules/manufacturing/tests/rules.rs`

```rust
#[tokio::test]
async fn tmp5b_a_suggestion_pressed_twice_at_once_is_one_order() -> Result<()> {
    use xlarge_module_manufacturing::planning;
    let (world, owner) = planning().await?;
    reorder_at(&world.handle, "KIT", "10").await?;
    let (one, two) = tokio::join!(
        planning::convert(&owner, "KIT"),
        planning::convert(&owner, "KIT")
    );
    let made = making::orders(&world.handle, Page::default(), Default::default()).await?;
    assert_eq!(
        made.rows.len(),
        1,
        "two presses: {:?} {:?}",
        one.map(|c| c.code).map_err(|e| e.code),
        two.map(|c| c.code).map_err(|e| e.code)
    );
    Ok(())
}
```

Failing line:

```
rules::tmp5b_a_suggestion_pressed_twice_at_once_is_one_order panicked at src/modules/manufacturing/tests/rules.rs:3130:5:
assertion `left == right` failed: two presses: Ok("URT-2026-0002") Ok("URT-2026-0001")
  left: 2
 right: 1
```

- **Confidence:** medium to high

### 40. The yearly report counts corrective actions by the UTC year

- **Where:** `src/modules/qms/src/annual.rs:138`
- **What happens:** Audits, reviews and complaints are counted by the workspace's day. Corrective actions are counted by the first four characters of a UTC time. In Istanbul one opened at 00:30 on 1 January 2026 is numbered `CAPA-2026-0001` and counted in 2025. The report is signed and frozen, so it cannot be made again.
- **Code:**

```rust
.iter()
.filter(|row| {
    row.get("opened_at")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|at| at.starts_with(&prefix))
})
```

- **Tried to refute:** The number of the same record takes its year from the workspace's day. The window is as long as the zone's distance from UTC, once a year. The test writes the row directly, with such a time.
- **Fix size:** small: turn the time into the workspace's day before taking the year.
- **Proof:** RUN. `src/modules/qms/tests/annual.rs`

```rust
#[tokio::test]
async fn tmp5b_a_capa_is_counted_in_the_workspace_s_year() -> Result<()> {
    let world = ready().await?;
    // The workspace has the platform's default zone here; say Istanbul's.
    // 00:30 on 1 January 2026 there is 21:30 on 31 December 2025 in UTC, and
    // the number, taken by the workspace's day, says 2026.
    world
        .handle
        .conn()
        .query(
            "CREATE capa SET number = 'CAPA-2026-0001', title = 'New year', source_kind = 'incident',
                 source_id = 'x', opened_by = type::record('app_user', $by),
                 opened_at = d'2025-12-31T21:30:00Z'",
        )
        .bind(("by", world.owner.actor().to_string()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let made = annual::make(
        &world.owner,
        NewReport {
            year: 2026,
            password: Some(PASSWORD.into()),
            app_code: None,
        },
    )
    .await?;
    assert_eq!(
        made.frozen.capas,
        1,
        "CAPA-2026-0001 in the report of 2026, zone {}",
        world.owner.timezone()
    );
    Ok(())
}
```

Failing line:

```
annual::tmp5b_a_capa_is_counted_in_the_workspace_s_year panicked at src/modules/qms/tests/annual.rs:242:5:
assertion `left == right` failed: CAPA-2026-0001 in the report of 2026, zone Europe/Istanbul
  left: 0
 right: 1
```

- **Confidence:** high for the behaviour; it is rarely met

### 41. A work centre's minutes a day cannot be emptied

- **Where:** `src/modules/manufacturing/src/making/work_centres.rs:114`, `src/modules/manufacturing/surfaces/centre.toml:28`
- **What happens:** The box is optional when a centre is added. Emptying it later is answered as saved, and the old number stays, so the centre keeps its limit and goes on giving work to the alternative centre.
- **Code:**

```rust
"LET $changed = (UPDATE type::record('mfg_centre', $id) SET
     name = $name ?? name,
     rate = IF $rate THEN <decimal>$rate ELSE rate END,
     minutes_a_day = $minutes ?? minutes_a_day,
```

- **Tried to refute:** An emptied box sends `null`, which this reads as "not mentioned". The platform has `mentioned_whole` for exactly this.
- **Fix size:** small: read the field as mentioned or not, and write `NONE` when it was emptied.
- **Proof:** RUN. `src/modules/manufacturing/tests/rules.rs`

```rust
#[tokio::test]
async fn tmp5b_a_centre_s_minutes_can_be_emptied() -> Result<()> {
    let shop = shop().await?;
    let centre = making::centre(&shop.handle, &shop.centre).await?;
    let changed = making::update_centre(
        &shop.handle,
        serde_json::from_value(
            json!({ "id": centre.id, "version": centre.version, "minutesADay": null }),
        )
        .expect("the box emptied"),
    )
    .await?;
    assert_eq!(changed.minutes_a_day, None, "emptied and saved");
    Ok(())
}
```

Failing line:

```
rules::tmp5b_a_centre_s_minutes_can_be_emptied panicked at src/modules/manufacturing/tests/rules.rs:3092:5:
assertion `left == right` failed: emptied and saved
  left: Some(480)
 right: None
```

- **Confidence:** high

### 42. The floor, OEE and causes screens stop at 200 work centres, inactive ones counted

- **Where:** `src/modules/manufacturing/src/floor.rs:571`, `src/modules/manufacturing/src/floor.rs:722`, `src/modules/manufacturing/src/floor.rs:791`
- **What happens:** All three read one page of 200 centres and drop the inactive ones afterwards. Later centres are missing with no sign of it. Inactive centres use up places, so the limit is met sooner than 200 in use.
- **Code:**

```rust
handle,
xlarge_platform::page::Page {
    cursor: None,
    limit: Some(200),
    query: None,
```

- **Tried to refute:** No pager is shown and no total is given. Few plants have this many centres, hence the last place. The floor list was run; the other two were read.
- **Fix size:** small: read every active centre, as confirming does with `all_centres`.
- **Proof:** RUN. `src/modules/manufacturing/tests/rules.rs`

```rust
#[tokio::test]
async fn tmp5b_every_centre_in_use_is_on_the_floor() -> Result<()> {
    let shop = shop().await?;
    shop.handle
        .conn()
        .query(
            "FOR $n IN 1..=205 {
                 CREATE mfg_centre SET company = company:the, code = 'A' + <string> (1000 + $n),
                     name = 'Centre', rate = 0dec;
             };",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let rows = floor::floors(&shop.owner).await?;
    assert!(
        rows.iter().any(|row| row.code == "PRESS"),
        "{} of 207 centres shown, PRESS not among them",
        rows.len()
    );
    Ok(())
}
```

Failing line:

```
rules::tmp5b_every_centre_in_use_is_on_the_floor panicked at src/modules/manufacturing/tests/rules.rs:3112:5:
200 of 207 centres shown, PRESS not among them
```

- **Confidence:** high for the behaviour; low for how often it is met

### 43. Labour on a repair or a service job takes the VAT code as free text

- **Where:** `src/modules/repair/surfaces/order.toml:244`, `src/modules/service/surfaces/job.toml:234`, `src/modules/repair/surfaces/order.toml:196`
- **What happens:** The part form picks the VAT from the sales taxes. The labour form beside it is a text box filled with `KDV20`. A workspace without a code of that name gets a refusal until somebody types a right one from memory.
- **Code:**

```toml
field = "vat"
label = "repair.field.vat"
input = "text"
example = "KDV20"
default = "KDV20"
checks = ["required"]
```

- **Tried to refute:** The code typed is checked on the server, so nothing wrong is saved; it is a form that lacks the choice its neighbour has.
- **Fix size:** small: the same picker as the part form, in both modules.
- **Proof:** read only, no test was run: it is what the surface file says.
- **Confidence:** medium

## What was read

### accounting, currency, uom, expense

- Read: source, schema, surfaces, English help and README of the four modules, and the callers of what they publish. Nothing found in currency.
- Not read in full: `docs/module-contract.md` (first part and rule 17 only); most accounting test files (parts only, `fx_receivables` not at all); the middle of `accounting/src/chart.rs`; unit tests at the end of `accounting/src/accrued.rs`; the end of currency's `central_bank` test; other languages (samples only); recent commits by title, with only some diffs.
- Run: 18 temporary tests, 17 fail as described above and 1 passed (the first dropped item).

### calibration, manufacturing, qms, repair

- In full: `src/`, `schema.surql`, `surfaces/`, the English help and the README of calibration, manufacturing, qms and repair.
- In part: their tests; their English texts; `docs/module-contract.md` (about the first quarter).
- Not read: the Turkish and German help and texts.
- Callers and neighbours, only the parts that touch these modules: `src/apps/server/src/fulfil_port.rs`, `src/apps/server/src/workspace_tables.rs`, subcontracting orders, recall packs, stock's kits and trace, equipment's and quality's published functions, the service job form. The emergency board's use was only searched for.

## Dropped

### accounting, currency, uom, expense

- Seal check reporting a break when a December entry is written in January: the test passed. A number series never goes back a year, so the late entry takes the next number of the new year.
- Hand entries accept amounts finer than the currency, while held entries refuse them: seen, but the effect was not shown.
- Two advances for one person within about a second may get the same code: a refusal and a retry, no wrong data.
- Expense category picker without a search: deliberate for choices with an `option_prefix`.
- Central bank rate replacing one typed by hand; the lock exception being used once: both documented.
- Held entries without a screen of their own; journals dated in UTC: stated as deliberate in comments.
- An emptied KPI box clearing the figure, and profitability rows that do not add up to the totals: the help says so.
- Rates, units and accounts lists: they page by cursor and stop correctly.

### calibration, manufacturing, qms, repair

- Repairs of a serial past the first page: the list has a pager and a test.
- Scrapping a removed part takes it from the shelf: stated in the module's text and pinned by a test.
- Child orders left as drafts after a failed confirm: documented.
- Value of the goods when an order is taken apart: documented.
- Escalation days of a corrective action one day off: the same rule is used throughout.
- A check that found the action not effective still closes it: by design, a new one is opened.
- The management review leaves customer feedback to be typed: the help says so.
- The yearly report's PDF leaves out the objectives, satisfaction and training hours that the screen has: a gap, not a wrong number.
- Reissuing a certificate moves the due date: documented.
- Two instruments with the same creation time at a page border of the usable list: needs an exact tie; not shown.
- `calibration.update` is missing from the list that ties an action to its record's history (`src/actions/doors.rs`): read only, small, and may be meant.
- Repair's warranty months, quote, receive, return and part removal have no form, and neither have a bill's kind and a step's alternative: missing screens rather than wrong ones.
- `EscalationDays.days` and `NewRating.score` in qms do not read a text number: no form sends them.
- The order that makes to order for a sale is not told the sale's company, unlike a purchase: read only, not followed to a wrong result.
- An order of a second company cannot be completed with `stock.no_production_place`, because the shared production place stands on the first company's warehouse (`src/modules/stock/src/published/places.rs:152`). It showed up in a run here while setting up another test; the fault is in the stock module, so it is only noted.
