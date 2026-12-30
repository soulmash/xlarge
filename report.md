# Modules 1: reading report

Modules: _template, communication, country, equipment, erp_import, invoice, livechat, personnel, work_orders.

Read at `main` of yerly-tech/xlarge, commit `ded65fa73cc3f01a22df151e1992e71e11c2dc13` (2026-12-30). No product code was changed.

30 findings: 28 have a temporary test that states the right behaviour, was run and fails today; 2 were only read. Each entry says which, and names any part of it that was only read. A few turn on what was intended, and they say so. The temporary tests are quoted here and are not in the repository.

## In short

1. Searching the receivables hides open invoices behind paid ones (test run, high)
2. Taking an advance's line off a draft loses the advance (test run, high)
3. A draft moved from a customer abroad to one at home keeps 0% VAT (test run, high)
4. Receivables aging groups by the customer's printed name (test run, high)
5. Profit by product and customer counts invoices the ledger leaves out (test run, high)
6. A line added while another is taken off blocks the draft (test run, high)
7. Payment days typed after a payment term leave the installments behind (test run, medium)
8. The European files name an exemption without its reason (test run, high)
9. Two inputs crash instead of being refused (test run, high)
10. Logging a mail on a partner always answers an error, although the mail is kept (test run, high)
11. A second company cannot load its opening balance for the same day (test run, high)
12. The SMS settings screen cannot store a key that works (test run, high)
13. Saving one SMS setting turns SMS off, or fails with a server error (test run, high)
14. A waiting site chat disappears from the list behind 500 newer ones (test run, high)
15. A chat that was closed opens again when the visitor answers the bot (test run, high)
16. A draft or cancelled vendor bill is counted as owed, and the opening balance is refused (test run, high)
17. A first question that is too long leaves an empty chat behind (test run, high)
18. Site chats are routed to an account that is closed (test run, high)
19. A staff card drops the overdue jobs first and does not say that jobs are missing (test run, high)
20. An expertise can only be given by typing an internal account id (test run, high)
21. Maintenance cost "until" a day counts work that was never done (test run, high)
22. Archiving a part takes its past cost out of the machine's total (test run, medium)
23. The 501st message in a chat is kept but answered as refused (test run, high)
24. Two searches do not find a name that starts with İ (test run, high)
25. A workbook with a number such as 2.375 is refused as a whole (test run, high)
26. An amount in a currency format with red negatives is read as a day (test run, medium)
27. Saying "done" twice moves the maintenance plan on a second time (test run, medium)
28. Work opened from a fault has no stage (test run, high)
29. Closed jobs and resolved faults still offer their fields for editing (read only, high)
30. Finished maintenance work is on no list (read only, medium)

## Findings: invoice

### 1. Searching the receivables hides open invoices behind paid ones

- **Where:** `src/modules/invoice/src/collections/book.rs:50`, `src/modules/invoice/src/collections/book/receivables.rs:45`
- **What happens:** The search takes the first N issued invoices that match, oldest first, paid ones included. Only afterwards are the paid ones dropped, and no next page is offered. For a customer whose first N invoices are paid (N is 200 on the screen, 3 in the palette) the search shows no open invoice, or only some, and says nothing. The person chasing money reads that the customer owes nothing. Even with nothing paid, matches past N are lost. The unsearched list is newest first; this one starts from the oldest.
- **Code:**

  ```
  book.rs:50:                 WHERE {RECEIVABLES_SEARCH}{READ_AND} ORDER BY id LIMIT $limit;
  receivables.rs:45:            .filter(|row| every || row.open > Decimal::ZERO)
  ```

- **Tried to refute:** The comment above the read says "no more heads than the page asked for" on purpose (spec 165), but that is about cost; it does not say open invoices may be missed. The filter runs after the limit and `next_cursor` is always `None`. The screen's first line promises "the issued invoices still open, newest first". The existing search tests only look for supplier returns.
- **Fix size:** small to medium: put the open amount in the query (the invoice already has a computed `owed`), order newest first, and give a cursor.
- **Proof:** RUN, the test fails. (The helpers it uses are at the end of this file.)

  ```rust
  #[tokio::test]
  async fn a_searched_receivable_behind_a_paid_one_is_found() -> Result<()> {
      let world = rules::ready().await?;
      let paid = issue(&world, &draft(&world, &world.customer).await?).await?;
      collections::record_payment(
          &world.ctx,
          NewPayment {
              id: paid.row.id.clone(),
              paid_on: "2026-09-30".into(),
              amount: d("120"),
              method: "transfer".into(),
              reference: None,
          },
      )
      .await?;
      let open = issue(&world, &draft(&world, &world.customer).await?).await?;
      let found = collections::receivables_page(
          &world.ctx,
          ReceivableFilter { show: None },
          Page {
              query: Some("Deniz".into()),
              limit: Some(1),
              cursor: None,
          },
      )
      .await?;
      let ids: Vec<&str> = found.rows.iter().map(|row| row.id.as_str()).collect();
      assert_eq!(
          (ids, found.next_cursor.clone()),
          (vec![open.row.id.as_str()], None),
          "the one open invoice of this customer"
      );
      Ok(())
  }
  ```

  Failing line:

  ```
  assertion `left == right` failed: the one open invoice of this customer
    left: ([], None)
   right: (["01MB4C200XAY8AP5PYMXN7H9BQ"], None)
  ```

- **Confidence:** high

### 2. Taking an advance's line off a draft loses the advance

- **Where:** `src/modules/invoice/src/invoices/editing.rs:293`, `src/modules/invoice/src/down.rs:392`
- **What happens:** The final invoice of an order carries a line that takes the paid advance off. `invoice.remove_line` deletes that line like any other but leaves the record that says the advance has been taken off (`invoice_down_deduction`). The invoice then asks for the whole amount again, and the advance still counts as used, so nothing offers it again on that draft. In the test the customer paid 60 of 120 and the issued invoice asks 120. The only way back is to throw the draft away.
- **Code:**

  ```
  editing.rs:293:            "DELETE type::record('invoice_line', $line);
  down.rs:392:             IF $taken_by != NONE AND record::exists($taken_by) {
  ```

- **Tried to refute:** No event on `invoice_line` clears the record and `remove_line` does not look at the line's kind. Throwing the whole draft away does clear it (`DROP_DRAFT`) and has a test. No screen has a button for removing a line, so this is reached through the action itself, for example over the API. The comment where the advances are deducted says "A draft without its advances would ask for them twice."
- **Fix size:** small: refuse to remove such a line, or delete the record in the same transaction.
- **Proof:** RUN, the test fails. (The helpers it uses are at the end of this file.)

  ```rust
  #[tokio::test]
  async fn an_advance_s_line_taken_off_gives_the_advance_back() -> Result<()> {
      let world = rules::ready().await?;
      let order = orders::create(
          &world.ctx,
          NewOrder {
              partner: world.customer.clone(),
              currency: None,
              note: None,
          },
      )
      .await?;
      orders::add_line(
          &world.ctx,
          xlarge_module_sales::model::NewLine {
              id: order.row.id.clone(),
              version: None,
              panel: None,
              product: None,
              variant: None,
              description: Some("A visit".into()),
              qty: d("1"),
              unit: None,
              unit_price: Some(d("100")),
              discount: None,
              vat_code: Some("KDV20".into()),
          },
      )
      .await?;
      let found = orders::get(&world.handle, &order.row.id).await?;
      orders::confirm(
          &world.ctx,
          xlarge_module_sales::model::At {
              id: order.row.id.clone(),
              version: found.row.version,
          },
      )
      .await?;
      down::issue_down_payment(&world.ctx, &order.row.id, "one", 6000).await?;
      let last = invoices::from_order(&world.ctx, &order.row.id).await?;
      assert_eq!(last.gross, d("60"));
      let of_the_advance = last
          .lines
          .iter()
          .find(|line| line.row.line_kind == "down_payment")
          .expect("the advance's line");
      // Refused, or the advance is free again: not gone from both.
      if let Ok(after) = invoices::remove_line(&world.ctx, &of_the_advance.row.id).await {
          let mut response = world
              .handle
              .conn()
              .query("SELECT VALUE record::id(id) FROM invoice_down_deduction")
              .await?;
          let marked: Vec<String> = response.take(0)?;
          let issued = issue(&world, &after).await.map(|issued| issued.open);
          assert!(
              marked.is_empty(),
              "marked as taken off by {marked:?}, and the invoice asks {:?}",
              issued.map_err(|err| err.code)
          );
      }
      Ok(())
  }
  ```

  Failing line:

  ```
  marked as taken off by ["01MB4BZW2YJYBKRD9CS14VM3M3"], and the invoice asks Ok(120.00)
  ```

- **Confidence:** high on what happens; medium on how often, as no screen offers it

### 3. A draft moved from a customer abroad to one at home keeps 0% VAT

- **Where:** `src/modules/invoice/src/fiscal.rs:288-292` (`apply_draft`), `src/modules/invoice/src/invoices/editing.rs:92` (`update` changes the customer and not the lines)
- **What happens:** A line added for a customer abroad is written at KDV0 with exemption 301 (export). When the draft's customer is changed to one at home, the lines stay as they are, and at issue nothing puts them right because a customer at home has no fiscal position. The home sale is issued at 0% VAT, with the export exemption, and is then frozen. Changing the customer is an ordinary edit of the draft's details.
- **Code:**

  ```
      let Some(position) =
          for_document(handle, &invoice.row.partner, &invoice.row.customer_country).await?
      else {
          return Ok(());
      };
  ```

- **Tried to refute:** The file checks (`rules.rs`) accept it: 301 makes the type ISTISNA, which is allowed at home. The other direction works, as issue applies the export position. No test or comment covers this direction. The original rate is not kept on the line, so issue cannot restore it on its own.
- **Fix size:** medium: when the customer changes, work the lines out again, which needs the rate the person chose; or refuse at issue an export exemption that came from another customer's position.
- **Proof:** RUN, the test fails. (The helpers it uses are at the end of this file.)

  ```rust
  #[tokio::test]
  async fn a_draft_moved_to_a_customer_at_home_is_taxed_at_home() -> Result<()> {
      let world = rules::ready().await?;
      let away = abroad(&world).await?;
      let made = draft(&world, &away).await?;
      let moved = invoices::update(
          &world.ctx,
          serde_json::from_value(json!({
              "id": made.row.id, "version": made.row.version, "partner": world.customer,
          }))
          .expect("a change"),
      )
      .await?;
      assert_eq!(moved.row.customer_country, "TR");
      let issued = issue(&world, &moved).await?;
      let of = &issued.lines[0].row;
      assert_eq!(
          (
              issued.row.profile.as_deref(),
              of.vat_code.as_str(),
              of.exemption_code.as_deref(),
              issued.vat
          ),
          (Some("earsiv"), "KDV20", None, d("20"))
      );
      Ok(())
  }
  ```

  Failing line:

  ```
  assertion `left == right` failed
    left: (Some("earsiv"), "KDV0", Some("301"), 0.00)
   right: (Some("earsiv"), "KDV20", None, 20)
  ```

- **Confidence:** high

### 4. Receivables aging groups by the customer's printed name

- **Where:** `src/modules/invoice/src/collections/book/receivables.rs:99`
- **What happens:** Each aging row is keyed by the name copied onto the invoice, not by the customer. A customer renamed between two invoices gets two rows, both with the same id. Two different customers with the same name are added together in one row that carries the first one's id, so one customer's debt is shown as the other's.
- **Code:**

  ```
  .entry((row.customer_name.clone(), row.currency.clone()))
              .or_insert_with(|| AgingRow {
                  id: row.partner.clone(),
  ```

- **Tried to refute:** The credits list in the same file is keyed by `row.partner`. The doc comment says "Each customer's open amount". Names are not unique, and invoices keep the old name on purpose (invariant 385), so a rename is enough. The existing aging tests use differently named customers.
- **Fix size:** small: key by the partner; choose one name to show and keep the order by name.
- **Proof:** RUN, the test fails. (The helpers it uses are at the end of this file.)

  ```rust
  #[tokio::test]
  async fn a_renamed_customer_has_one_aging_row() -> Result<()> {
      let world = rules::ready().await?;
      issue(&world, &draft(&world, &world.customer).await?).await?;
      let kept = xlarge_module_partners::actions::get(&world.handle, &world.customer).await?;
      xlarge_module_partners::actions::update(
          &world.handle,
          &world.customer,
          serde_json::from_value(json!({ "version": kept.version, "name": "Deniz Su Inc." }))
              .expect("a change"),
      )
      .await?;
      issue(&world, &draft(&world, &world.customer).await?).await?;
      let aged = collections::aging(&world.ctx).await?;
      let totals: Vec<(String, Decimal)> = aged
          .rows
          .iter()
          .map(|row| (row.id.clone(), row.total))
          .collect();
      assert_eq!(totals, [(world.customer.clone(), d("240"))]);
      Ok(())
  }

  #[tokio::test]
  async fn two_customers_of_one_name_have_an_aging_row_each() -> Result<()> {
      let world = rules::ready().await?;
      let other = partner(&world, "Deniz Su", "2222222224").await?;
      issue(&world, &draft(&world, &world.customer).await?).await?;
      issue(&world, &draft(&world, &other).await?).await?;
      let aged = collections::aging(&world.ctx).await?;
      let totals: Vec<Decimal> = aged.rows.iter().map(|row| row.total).collect();
      assert_eq!(totals, [d("120"), d("120")]);
      Ok(())
  }
  ```

  Failing line:

  ```
  a_renamed_customer_has_one_aging_row:
  assertion `left == right` failed
    left: [("01MB4BMZ1GGYPJV11V18C9Q2AF", 120.00), ("01MB4BMZ1GGYPJV11V18C9Q2AF", 120.00)]
   right: [("01MB4BMZ1GGYPJV11V18C9Q2AF", 240)]
  
  two_customers_of_one_name_have_an_aging_row_each:
  assertion `left == right` failed
    left: [240.00]
   right: [120, 120]
  ```

- **Confidence:** high

### 5. Profit by product and customer counts invoices the ledger leaves out

- **Where:** `src/modules/invoice/src/posting.rs:876` (`sold`), against `src/modules/invoice/src/posting.rs:396` (`to_post`)
- **What happens:** An invoice brought in from another program is not posted to the ledger. `sold` still returns its lines. Accounting's profitability screen takes its total from the ledger and its rows by product and customer from `sold` (`src/modules/accounting/src/profit.rs:148`), so for a period with brought invoices the rows add up to more than the total.
- **Code:**

  ```
  posting.rs:876:             WHERE number != NONE AND state = 'issued' AND kind = 'sale'
  posting.rs:880:             WHERE reversal_closings != NONE AND brought != true {READ_AND} ORDER BY number;
  posting.rs:396:             WHERE number != NONE AND brought != true {READ_AND} ORDER BY number"
  ```

- **Tried to refute:** `sold`'s own comment says each document's lines add up "to what the ledger posts for it, so a profit by product or customer meets the books", and its second query leaves brought invoices out. The returns it reads (from about line 895) have no such condition either, while `to_post` has it for returns (line 696). `invoice.product_margins` also reads `sold`; there a brought sale may be wanted, which is for the owner to decide.
- **Fix size:** small: the same condition on both reads, or a separate answer for the margins screen.
- **Proof:** RUN, the test fails. (The helpers it uses are at the end of this file.)

  ```rust
  #[tokio::test]
  async fn what_was_sold_meets_what_the_ledger_posts() -> Result<()> {
      let world = rules::ready().await?;
      published::bring(
          &world.ctx,
          published::BroughtInvoice {
              partner: Some(world.customer.clone()),
              partner_kind: None,
              number: "B-1".into(),
              currency: "TRY".into(),
              written_on: "2026-09-10".into(),
              due_on: "2026-10-10".into(),
              total: d("12"),
              paid: Decimal::ZERO,
              lines: vec![published::BroughtLine {
                  sku: None,
                  description: "From the other program".into(),
                  qty: d("1"),
                  unit_price: d("10"),
                  vat_code: "KDV20".into(),
              }],
          },
      )
      .await?;
      issue(&world, &draft(&world, &world.customer).await?).await?;
      let posted: Decimal = published::to_post(&world.handle, "Europe/Istanbul")
          .await?
          .iter()
          .map(|entry| entry.net)
          .sum();
      let sold: Decimal = published::sold(&world.handle, "2026-09-01", "2026-09-30")
          .await?
          .iter()
          .map(|line| line.net)
          .sum();
      assert_eq!(sold, posted);
      Ok(())
  }
  ```

  Failing line:

  ```
  assertion `left == right` failed
    left: 110.00
   right: 100.00
  ```

- **Confidence:** high on the mismatch (the profitability screen itself was read, not run)

### 6. A line added while another is taken off blocks the draft

- **Where:** `src/modules/invoice/src/invoices/editing.rs:285-300` (`remove_line`), `src/modules/invoice/src/invoices/editing.rs:219` (`add_line`)
- **What happens:** `remove_line` reads the lines, then renumbers the ones it read. It neither waits its turn nor checks that the draft is unchanged. A line added in between keeps its old number and leaves a hole (1, 2, 4). The next `add_line` numbers by counting, lands on 4 and is refused as a duplicate, every time, until some line is removed.
- **Code:**

  ```
  editing.rs:219:             LET $next = array::len(SELECT VALUE id FROM invoice_line WHERE invoice = $invoice) + 1;
  editing.rs:293:            "DELETE type::record('invoice_line', $line);
               FOR $at IN $left {
  ```

- **Tried to refute:** `add_line` and the advance's line both take the turn (`series::hold`); `remove_line` does not. The unique index on invoice and position prevents a double number but causes the refusal. The advance's line uses the highest number plus one, so it does not have this problem. No screen offers removing a line, so two callers of the action are needed.
- **Fix size:** small: take the turn, renumber what is there inside the transaction, and use the highest number plus one in `add_line`.
- **Proof:** RUN, the test fails. (The helpers it uses are at the end of this file.)

  ```rust
  #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
  async fn a_line_added_while_another_is_taken_off_leaves_no_hole() -> Result<()> {
      let world = rules::ready().await?;
      for round in 0..40 {
          let made = draft(&world, &world.customer).await?;
          let id = made.row.id.clone();
          for _ in 0..2 {
              invoices::add_line(&world.ctx, line(&id, "KDV20")).await?;
          }
          let first = made.lines[0].row.id.clone();
          let (a, b) = (world.ctx.clone(), world.ctx.clone());
          let more = line(&id, "KDV20");
          let adding = tokio::spawn(async move { invoices::add_line(&a, more).await });
          let taking = tokio::spawn(async move { invoices::remove_line(&b, &first).await });
          let added = adding.await.expect("a task").is_ok();
          let taken = taking.await.expect("a task").is_ok();
          let now = invoices::get(&world.handle, &id).await?;
          let at: Vec<i64> = now.lines.iter().map(|line| line.row.position).collect();
          let next = invoices::add_line(&world.ctx, line(&id, "KDV20")).await;
          assert!(
              next.is_ok(),
              "round {round}: added {added}, taken {taken}, positions {at:?}, then {:?}",
              next.err().map(|err| err.code)
          );
      }
      Ok(())
  }
  ```

  Failing line:

  ```
  round 0: added true, taken true, positions [1, 2, 4], then Some("db.duplicate")
  ```

- **Confidence:** high (it happened in the first round)

### 7. Payment days typed after a payment term leave the installments behind

- **Where:** `src/modules/invoice/src/invoices/editing.rs:92`, `src/modules/invoice/src/terms.rs:207`
- **What happens:** Once a term is applied, changing the draft's payment days moves the due day but not the term's copied installments. The issued invoice then says two things: "Net 30" with its one installment due 30 October, and the invoice due 29 November. Overdue days and the aging follow the later day.
- **Code:**

  ```
  editing.rs:92:                 payment_days = $days, due_on = $due,
  terms.rs:207:    let anchor = shift(&row.due_on, -row.payment_days)?;
  ```

- **Tried to refute:** The payment days are an editable field on the draft's screen. The terms test covers adding a line and applying another term, not this. Applying a term has no screen of its own, so the term must come through the action.
- **Fix size:** small: clear the term when the days are typed, or refuse the change while a term is on.
- **Proof:** RUN, the test fails. (The helpers it uses are at the end of this file.)

  ```rust
  #[tokio::test]
  async fn payment_days_typed_after_a_term_move_what_is_due() -> Result<()> {
      let world = rules::ready().await?;
      let made = draft(&world, &world.customer).await?;
      let term = terms::save(
          &world.ctx,
          NewPaymentTerm {
              name: "Net 30".into(),
              discount_percent: None,
              discount_days: None,
              lines: vec![PaymentInstallment {
                  percent: d("100"),
                  days: 30,
              }],
          },
      )
      .await?;
      let applied = terms::apply(
          &world.ctx,
          ApplyPaymentTerm {
              id: made.row.id.clone(),
              term: term.id,
              version: made.row.version,
          },
      )
      .await?;
      let changed = invoices::update(
          &world.ctx,
          serde_json::from_value(json!({
              "id": applied.row.id, "version": applied.row.version, "paymentDays": 60,
          }))
          .expect("a change"),
      )
      .await?;
      let issued = issue(&world, &changed).await?;
      let last = issued
          .terms
          .as_ref()
          .and_then(|terms| terms.lines.last())
          .map(|line| line.due_on.clone());
      assert_eq!(last.unwrap_or(issued.row.due_on.clone()), issued.row.due_on);
      Ok(())
  }
  ```

  Failing line:

  ```
  assertion `left == right` failed
    left: "2026-10-30"
   right: "2026-11-29"
  ```

- **Confidence:** medium to high (which of the two should win is a choice)

### 8. The European files name an exemption without its reason

- **Where:** `src/modules/invoice/src/files/ubl.rs:173`, `src/modules/invoice/src/files/cii.rs:226`
- **What happens:** A line without VAT and with an exemption code is written in tax category E in the Peppol, XRechnung, CII and Factur-X files, but neither the code nor the reason is written. EN 16931 rule BR-E-10 asks for one of the two in every category E total, so a receiver that validates the file would refuse it. An export (301) is such an invoice, which is the main use of these files.
- **Code:**

  ```
  ubl.rs:172:            "<cac:TaxCategory><cbc:ID>{}</cbc:ID><cbc:Percent>{}</cbc:Percent><cac:TaxScheme><cbc:ID>VAT</cbc:ID></cac:TaxScheme></cac:TaxCategory>",
  ubl.rs:173:            category(rate, exemption),
  ```

- **Tried to refute:** The reason is already kept on the line (`exemption_reason`) and the UBL-TR file writes it. The README part on these files does not mention it. The pinned samples have only a line with VAT.
- **Fix size:** small: write the code or the reason in the total, in both writers.
- **Proof:** RUN, the test fails. (The helpers it uses are at the end of this file.)

  ```rust
  #[tokio::test]
  async fn an_exempt_total_says_why_in_the_european_file() -> Result<()> {
      let world = rules::ready().await?;
      crate::filing::untaxed(&world.ctx, &world.customer).await?;
      let made = invoices::create(
          &world.ctx,
          NewInvoice {
              partner: world.customer.clone(),
              currency: None,
              payment_days: None,
              note: None,
          },
      )
      .await?;
      invoices::add_line(&world.ctx, line(&made.row.id, "KDV0")).await?;
      let made = invoices::get(&world.handle, &made.row.id).await?;
      let issued = issue(&world, &made).await?;
      assert_eq!(issued.lines[0].row.exemption_code.as_deref(), Some("351"));
      let seller = identity::get(&world.handle).await?;
      let ubl = files::document(&issued, &seller, None, None, files::Kind::Peppol);
      assert!(ubl.contains("<cac:TaxCategory><cbc:ID>E</cbc:ID>"));
      let cii = files::document(&issued, &seller, None, None, files::Kind::FacturX);
      assert!(
          ubl.contains("<cbc:TaxExemptionReason") && cii.contains("<ram:ExemptionReason"),
          "category E without a reason"
      );
      Ok(())
  }
  ```

  Failing line:

  ```
  category E without a reason
  ```

- **Confidence:** high that it is missing; medium on the refusal: the rule is quoted from knowledge of the standard and no validator was run

### 9. Two inputs crash instead of being refused

- **Where:** `src/modules/invoice/src/invoices.rs:228`, `src/modules/invoice/src/collections/returns.rs:164`
- **What happens:** (1) Payment days far past the calendar (100,000,000) crash the request; only days below nought are refused. (2) A customer's return invoice number that is 16 bytes long with a two-byte letter in third place, such as `ABĞ202600000001`, crashes instead of answering that it is not an invoice number.
- **Code:**

  ```
  invoices.rs:228:    Ok((start + chrono::Duration::days(days))
  returns.rs:163:            let valid = given.len() == 16
  returns.rs:164:                && given[..3].chars().all(|c| c.is_ascii_alphanumeric())
  ```

- **Tried to refute:** `terms.rs` does the same sum with the checked form. `rules.rs` checks `is_ascii()` before it cuts a number. Nothing is written in either case. What the person sees of the crash was not looked into.
- **Fix size:** small: use the checked sum, and check `is_ascii()` first.
- **Proof:** RUN, the test fails. (The helpers it uses are at the end of this file.)

  ```rust
  #[tokio::test]
  async fn payment_days_past_the_calendar_are_refused() -> Result<()> {
      let world = rules::ready().await?;
      let refused = invoices::create(
          &world.ctx,
          NewInvoice {
              partner: world.customer.clone(),
              currency: None,
              payment_days: Some(100_000_000),
              note: None,
          },
      )
      .await;
      assert!(refused.is_err());
      Ok(())
  }

  #[tokio::test]
  async fn a_return_number_with_a_letter_of_two_bytes_is_refused() -> Result<()> {
      let world = rules::ready().await?;
      let sale = issue(&world, &draft(&world, &world.customer).await?).await?;
      let refused = collections::start_return(
          &world.ctx,
          NewReturn {
              id: sale.row.id,
              document_kind: "return_invoice".into(),
              document_number: Some("ABĞ202600000001".into()),
              document_on: "2026-09-30".into(),
              note: None,
          },
      )
      .await
      .expect_err("not a number of the tax authority's");
      assert_eq!(refused.code, "invoice.not_an_invoice_number");
      Ok(())
  }
  ```

  Failing line:

  ```
  `NaiveDate + TimeDelta` overflowed
  
  end byte index 3 is not a char boundary; it is inside 'Ğ' (bytes 2..4 of string)
  ```

- **Confidence:** high; low severity

### Helpers of the tests

The tests stand in one file beside `rules.rs` and use its `ready()`.

```rust
use rust_decimal::Decimal;
use serde_json::json;
use xlarge_module_invoice::model::{
    ApplyPaymentTerm, Invoice, Issuing, NewInvoice, NewLine, NewPayment, NewPaymentTerm, NewReturn,
    PaymentInstallment, ReceivableFilter,
};
use xlarge_module_invoice::{collections, down, files, identity, invoices, published, terms};
use xlarge_module_sales::orders::{self, NewOrder};
use xlarge_platform::error::Result;
use xlarge_platform::page::Page;

use super::rules::{self, World};

fn d(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a number")
}

fn line(id: &str, vat: &str) -> NewLine {
    NewLine {
        id: id.into(),
        product: None,
        description: Some("Analysis".into()),
        qty: d("1"),
        unit: None,
        unit_price: d("100"),
        discount: None,
        vat_code: vat.into(),
        withholding_code: None,
    }
}

async fn draft(world: &World, partner: &str) -> Result<Invoice> {
    let made = invoices::create(
        &world.ctx,
        NewInvoice {
            partner: partner.into(),
            currency: None,
            payment_days: None,
            note: None,
        },
    )
    .await?;
    invoices::add_line(&world.ctx, line(&made.row.id, "KDV20")).await?;
    invoices::get(&world.handle, &made.row.id).await
}

async fn issue(world: &World, draft: &Invoice) -> Result<Invoice> {
    invoices::issue(
        &world.ctx,
        Issuing {
            id: draft.row.id.clone(),
            version: draft.row.version,
            rate: None,
        },
    )
    .await
}

async fn partner(world: &World, name: &str, tax: &str) -> Result<String> {
    Ok(xlarge_module_partners::actions::create(
        &world.handle,
        serde_json::from_value(json!({
            "name": name, "kind": "customer", "taxNumber": tax,
            "address": "Kordon 2", "city": "Izmir", "district": "Konak",
        }))
        .expect("a partner"),
    )
    .await?
    .id)
}

async fn abroad(world: &World) -> Result<String> {
    let id = xlarge_module_partners::actions::create(
        &world.handle,
        serde_json::from_value(
            json!({ "name": "Rhein Labor GmbH", "kind": "customer", "city": "Cologne" }),
        )
        .expect("a partner"),
    )
    .await?
    .id;
    let found = identity::partner_fiscal(&world.handle, &id).await?;
    identity::set_partner_fiscal(
        &world.ctx,
        serde_json::from_value(json!({ "id": id, "version": found.version, "country": "de" }))
            .expect("a change"),
    )
    .await?;
    Ok(id)
}
```

## Findings: _template, communication, country, equipment, erp_import, livechat, personnel, work_orders

### 10. Logging a mail on a partner always answers an error, although the mail is kept

- **Where:** `src/modules/communication/src/addin.rs:80`, `src/modules/communication/src/addin.rs:62`
- **What happens:** The add-in action `communication.log_mail` writes the mail and then answers `communication.mail_not_logged` with status 500. The caller sees a failure and tries again, and each try keeps the same mail once more. When the partner does not exist, the person also gets the server error, not the reason `communication.mail_no_partner`. The cause: the answer is read from statement 0, which is the `LET`; the `CREATE` is statement 2, and errors of the statements are never checked.
- **Code:**

```
found
    .take::<Option<Logged>>(0)
    .map_err(AppError::from)?
    .ok_or_else(|| AppError::internal("communication.mail_not_logged"))
```

- **Tried to refute:** Looked for a test of a mail that is kept: `tests/sms.rs` only sends a subject that is too long. No screen calls the action; the add-in and the API do.
- **Fix size:** small: read the statement that answers, and check the response for errors.
- **Proof:** RUN, the test fails.

  In `src/modules/communication/tests/`:

```rust
/// A mail logged on a partner is answered, not refused after it is written.
#[tokio::test]
async fn a_logged_mail_is_answered() -> Result<()> {
    let (handle, owner, registry) = ready().await?;
    handle
        .conn()
        .query("CREATE partner:acme SET code = 'P-1', name = 'Acme', kind = 'customer'")
        .await?
        .check()?;
    let mail = json!({ "partner": "acme", "subject": "Offer", "from": "ada@example.com" });
    let answer = registry.call(&owner, "communication.log_mail", mail).await;
    let kept: Option<i64> = handle
        .conn()
        .query("RETURN count(SELECT id FROM logged_mail)")
        .await?
        .take(0)?;
    assert!(answer.is_ok(), "rows kept: {kept:?}, answer: {answer:?}");
    Ok(())
}
```

Failing line:

```
rows kept: Some(1), answer: Err(AppError { code: "communication.mail_not_logged", params: {}, field: None, status: 500 })
```

  In `src/modules/communication/tests/`:

```rust
/// A partner that is not there is named as the reason.
#[tokio::test]
async fn a_mail_on_no_partner_says_so() -> Result<()> {
    let (_handle, owner, registry) = ready().await?;
    let mail = json!({ "partner": "nobody", "subject": "Offer", "from": "ada@example.com" });
    let refused = registry
        .call(&owner, "communication.log_mail", mail)
        .await
        .expect_err("no such partner");
    assert_eq!(refused.code, "communication.mail_no_partner");
    Ok(())
}
```

Failing line:

```
left: "communication.mail_not_logged"
right: "communication.mail_no_partner"
```

- **Confidence:** high

### 11. A second company cannot load its opening balance for the same day

- **Where:** `src/modules/erp_import/src/plan/store.rs:47`, `src/modules/erp_import/src/opening.rs:162`, `src/modules/erp_import/schema.surql:27`
- **What happens:** The mark that an opening was loaded is kept by day only, without the company. When company A has loaded its opening for 1 January, company B is refused with `erp_import.disagrees` for that day. If the figures of B are the same as those of A, the load says "left" and posts nothing for B: the person is told that the entry is there when it is not. The posting key in the ledger does carry the company (`erp_import.opening:{company}:{day}`), so one entry per company and day is what was meant. The same mark is used for invoices by External ID: reading it the same way, an invoice whose External ID is in use in another company is left or refused too; that part was not run.
- **Code:**

```
.query(
    "SELECT VALUE fingerprint FROM ONLY erp_import_link
     WHERE kind = $kind AND external_id = $external_id",
```

```
DEFINE INDEX OVERWRITE erp_import_link_key ON erp_import_link FIELDS kind, external_id UNIQUE;
```

- **Tried to refute:** The help says a dry run belongs to its company, and `tests/company.rs` proves that an invoice number used in one company is free in the other, so sharing is not intended for company data. Partners and products are shared by all companies, so their marks are right as they are.
- **Fix size:** medium: a company on the marks of openings and invoices, the unique index with it, and old rows given to the first company.
- **Proof:** RUN, the test fails.

  In `src/modules/erp_import/tests/`:

```rust
/// Two companies of one workspace open their books on the same day.
#[tokio::test]
async fn a_second_company_opens_its_books_on_the_same_day() -> Result<()> {
    let world = World::new().await?;
    let mut entries = Vec::new();
    for (company, amount) in [("the", "15"), ("south", "70")] {
        let ctx = world.owner_in(company).await?;
        let csv = format!("Code,Debit,Credit,Partner\n100,{amount},,\n500,,{amount},\n");
        let file = world
            .hold(&ctx, "opening.csv", csv.into_bytes(), "text/csv")
            .await?;
        let body = json!({"files": [{"role": "opening", "file": file, "day": "2026-01-01"}]});
        let (_, report) = world.load(&ctx, body).await?;
        entries.push((
            company,
            row(&report, "opening", "2026-01-01")["outcome"].clone(),
            row(&report, "opening", "2026-01-01")["code"].clone(),
        ));
    }
    assert_eq!(entries[0].1, "created", "{entries:?}");
    assert_eq!(entries[1].1, "created", "{entries:?}");
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: [("the", String("created"), Null), ("south", String("refused"), String("erp_import.disagrees"))]
  left: String("refused")
 right: "created"
```

  In `src/modules/erp_import/tests/`:

```rust
/// The same figures in the second company are its own entry, not one kept.
#[tokio::test]
async fn the_same_opening_in_a_second_company_is_posted_there() -> Result<()> {
    let world = World::new().await?;
    for company in ["the", "south"] {
        let ctx = world.owner_in(company).await?;
        let csv = "Code,Debit,Credit,Partner\n100,15,,\n500,,15,\n";
        let file = world
            .hold(&ctx, "opening.csv", csv.as_bytes().to_vec(), "text/csv")
            .await?;
        let body = json!({"files": [{"role": "opening", "file": file, "day": "2026-01-01"}]});
        let (_, report) = world.load(&ctx, body).await?;
        assert_eq!(
            row(&report, "opening", "2026-01-01")["outcome"],
            "created",
            "{company}"
        );
    }
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: south
  left: String("left")
 right: "created"
```

- **Confidence:** high

### 12. The SMS settings screen cannot store a key that works

- **Where:** `src/modules/communication/surfaces/sms.toml:84`, `src/modules/communication/src/sms.rs:321`
- **What happens:** Every provider needs two values: Netgsm a user name and a password, İleti Merkezi a key and a hash, Twilio an account and a token. The server takes them from one key that must hold a line break between the two. The screen has one single-line password box, where a line break cannot be typed, and nothing says that two values are needed. The key is accepted and shown as kept, SMS shows as configured, and every message is then refused with `sms.keys_missing`.
- **Code:**

```
field = "key"
label = "communication.field.sms_key"
input = "password"
```

```
let pieces: Vec<&str> = opened.split('\n').collect();
let channel = match row.provider.as_str() {
    "netgsm" => {
```

- **Tried to refute:** The input kind `password` is drawn as an ordinary one-line password input (`src/apps/web/src/components/field.tsx`). The tests pass because they send `"user\npass"` to the action directly. The help and the example text do not mention a second value.
- **Fix size:** medium: two boxes, with names that fit the chosen provider, joined on the server.
- **Proof:** RUN, the test fails.

  In `src/modules/communication/tests/`:

```rust
/// A key typed on the screen, whose box holds one line, is a key SMS can use.
/// The adapter refuses it before it calls anybody.
#[tokio::test]
async fn a_key_typed_in_one_line_is_usable() -> Result<()> {
    let (handle, owner, registry) = ready().await?;
    xlarge_module_partners::credits::top_up(&handle, 1_000, None, None).await?;
    let shown = registry
        .call(
            &owner,
            "communication.set_sms_settings",
            json!({ "open": true, "provider": "netgsm", "sender": "ACME", "key": "user pass" }),
        )
        .await?;
    assert_eq!(shown["configured"], json!(true));
    let refused = registry
        .call(
            &owner,
            "communication.sms_send",
            json!({ "to": "0555 111 22 33", "body": "Hello" }),
        )
        .await
        .err()
        .map(|err| err.code);
    assert_ne!(refused.as_deref(), Some("sms.keys_missing"));
    Ok(())
}
```

Failing line:

```
assertion `left != right` failed
  left: Some("sms.keys_missing")
 right: Some("sms.keys_missing")
```

- **Confidence:** high

### 13. Saving one SMS setting turns SMS off, or fails with a server error

- **Where:** `src/modules/communication/src/sms.rs:289`, `src/modules/communication/surfaces/sms.toml:55`
- **What happens:** The form does not start from the stored values: its boxes have no `default`, and a box left alone is not sent. The server then writes all settings from what came. (1) The owner changes only the sender: the switch was not sent, reads as off, and SMS stops for the whole workspace without a word. (2) The owner enters only a new key: the empty sender is written as null, the database refuses it, and the person gets `db.unexpected`, status 500. In both cases the provider must be picked again too.
- **Code:**

```
"LET $was = type::record('sms_settings', 'the').*;
 IF $was != NONE AND $version != $was.version {{ THROW '{STALE}' }};
 UPSERT type::record('sms_settings', 'the') SET
     open = $open, provider = $provider, sender = $sender,
     version = ($was.version ?? 0) + 1;
 IF $sealed {{ UPSERT type::record('sms_secret', 'the') SET
```

- **Tried to refute:** `withDefaults` in `src/apps/web/src/checks.ts` sends only typed values and declared defaults; other forms use a default such as `"/settings/open"` for this. The Detail card above the form shows the stored values, but the form does not read them.
- **Fix size:** small: defaults from `/settings/...` on the three fields, and an absent field keeps its value on the server.
- **Proof:** RUN, the test fails.

  In `src/modules/communication/tests/`:

```rust
/// A change that says nothing of the switch leaves it on.
#[tokio::test]
async fn a_new_sender_alone_leaves_the_switch_on() -> Result<()> {
    let (_handle, owner, registry) = ready().await?;
    registry
        .call(
            &owner,
            "communication.set_sms_settings",
            json!({ "open": true, "provider": "netgsm", "sender": "ACME", "key": "user\npass" }),
        )
        .await?;
    // What the screen sends when the owner picks the provider and types a sender.
    let after = registry
        .call(
            &owner,
            "communication.set_sms_settings",
            json!({ "provider": "netgsm", "sender": "ACME LTD", "version": 1 }),
        )
        .await?;
    assert_eq!(after["open"], json!(true), "{after}");
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: {"open":false,"provider":"netgsm","sender":"ACME LTD","keySet":true, ... "version":2}
  left: Bool(false)
 right: Bool(true)
```

  In `src/modules/communication/tests/`:

```rust
/// The form sends only what was typed: a new key alone keeps the rest.
#[tokio::test]
async fn a_new_key_alone_keeps_the_switch_and_the_sender() -> Result<()> {
    let (_handle, owner, registry) = ready().await?;
    registry
        .call(
            &owner,
            "communication.set_sms_settings",
            json!({ "open": true, "provider": "netgsm", "sender": "ACME", "key": "user\npass" }),
        )
        .await?;
    // What the screen sends when the owner picks the provider and types a key.
    let after = registry
        .call(
            &owner,
            "communication.set_sms_settings",
            json!({ "provider": "netgsm", "key": "user\nnewpass", "version": 1 }),
        )
        .await?;
    assert_eq!(
        (after["open"].clone(), after["sender"].clone()),
        (json!(true), json!("ACME"))
    );
    Ok(())
}
```

Failing line:

```
Error: AppError { code: "db.unexpected", params: {}, field: Some("sender"), status: 500 }
```

- **Confidence:** high

### 14. A waiting site chat disappears from the list behind 500 newer ones

- **Where:** `src/modules/livechat/src/chat/conversations.rs:375`
- **What happens:** The list reads the 500 newest conversations and only then applies the state and the search. A visitor who still waits, or left an offline message, is not shown under "open" or "offline" when 500 newer chats exist, even if all of those are closed. A search by name or address also looks at those 500 only. The answer always says `"nextCursor": null`, so nothing tells the operator that something is missing.
- **Code:**

```
"SELECT {CONVERSATION_FIELDS}, record::id(channel) AS channel
 FROM livechat_conversation WHERE true {READ_AND} ORDER BY last_at DESC LIMIT 500"
```

```
if state
    .as_deref()
    .is_some_and(|state| state != "all" && conversation.state != state)
```

- **Tried to refute:** No other screen lists the older chats, and no note on the screen names a limit. A list that filters in the query is normal elsewhere in the product.
- **Fix size:** medium: filter in the query and page with a cursor.
- **Proof:** RUN, the test fails.

  In `src/modules/livechat/tests/`:

```rust
/// An open chat older than five hundred others is still in the open list.
#[tokio::test]
async fn an_open_chat_is_listed_behind_many_closed_ones() -> Result<()> {
    let (_db, handle, _owner) = world(None).await?;
    let waiting = chat::open(
        &handle,
        Opening {
            name: Some("Waiting".into()),
            ..Opening::default()
        },
        Utc::now() - Duration::days(1),
    )
    .await?;
    for n in 1..=500 {
        chat::open(
            &handle,
            Opening::default(),
            Utc::now() - Duration::minutes(1000 - n),
        )
        .await?;
    }
    handle
        .conn()
        .query(
            "UPDATE livechat_conversation SET state = 'closed', version = version + 1
             WHERE record::id(id) != $id",
        )
        .bind(("id", waiting.id.clone()))
        .await?
        .check()?;
    let open = chat::conversations(&handle, Some("open".into()), None).await?;
    assert_eq!(open.len(), 1, "open chats listed");
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: open chats listed
  left: 0
 right: 1
```

- **Confidence:** high

### 15. A chat that was closed opens again when the visitor answers the bot

- **Where:** `src/modules/livechat/src/chat/bot.rs:188`, `src/modules/livechat/src/chat/messages.rs:158`
- **What happens:** Closing a chat does not end the bot. If the visitor had not finished the bot steps, the page still shows the bot question instead of the message box, and answering it runs the script on. At the hand-over step the state is written as "open" (or "offline"), so the closed chat is back in the queue. The help says: "Once you confirm **Close**, you cannot reopen the chat."
- **Code:**

```
"UPDATE type::record('livechat_conversation', $id) SET
     bot_done = true, bot_step = bot_step + 1,
     state = $state ?? state,
```

```
"LET $done = (UPDATE type::record('livechat_conversation', $id)
     SET state = 'closed', last_at = time::now(), version = version + 1
     WHERE version = $version AND company = type::record('company', $company)
```

- **Tried to refute:** `say` and `reply` both check for "closed"; `bot_answer` and `run_auto` do not. The site page draws the bot form whenever a step is waiting, whatever the state (`src/apps/server/src/livechat.rs:331`). The existing test of a closed chat has no bot.
- **Fix size:** small: end the bot on close, and never change the state of a closed chat in `finish_bot`.
- **Proof:** RUN, the test fails.

  In `src/modules/livechat/tests/`:

```rust
/// A chat an operator closed stays closed when the visitor presses a button.
#[tokio::test]
async fn a_closed_chat_stays_closed_when_the_bot_is_answered() -> Result<()> {
    let (_db, handle, owner) = world(Some("choice: Topic | Sales | Support\nhandover")).await?;
    let opened = chat::open(&handle, Opening::default(), Utc::now()).await?;
    let seen = chat::get(&handle, &opened.id).await?;
    let closed = chat::close(&owner, &opened.id, seen.conversation.version).await?;
    assert_eq!(closed.conversation.state, "closed");
    let _ = chat::bot_answer(
        &handle,
        &opened.token,
        BotAnswer {
            choice: Some(0),
            text: None,
        },
        Utc::now(),
    )
    .await;
    let after = chat::get(&handle, &opened.id).await?;
    assert_eq!(after.conversation.state, "closed");
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed
  left: "open"
 right: "closed"
```

- **Confidence:** high

### 16. A draft or cancelled vendor bill is counted as owed, and the opening balance is refused

- **Where:** `src/modules/erp_import/src/invoices.rs:259`, `src/modules/erp_import/src/invoices.rs:274`
- **What happens:** The import compares the supplier lines of the opening with the open amounts of the vendor bills in the invoice file. It adds the residual of every bill, before the status is looked at. A bill that is a draft or cancelled in the other system is not in its trial balance, so a right opening file is refused with `erp_import.opening_diff`. The person cannot load the opening until those bills are taken out of the file by hand. The currency of a bill is not looked at either (read, not run).
- **Code:**

```
    && amount > Decimal::ZERO
    && !doc.partner.is_empty()
    && !doc.number.is_empty()
{
    part.bill_residuals.push(plan::PartnerMoney {
        partner: doc.partner.clone(),
```

- **Tried to refute:** For a customer invoice the status is checked a few lines further down, and drafts and cancelled ones do not count. The help only says that a vendor bill is skipped.
- **Fix size:** small: count only posted bills.
- **Proof:** RUN, the test fails. The loop stops at its first state, "draft".

  In `src/modules/erp_import/tests/`:

```rust
/// A vendor bill that was never posted, or was cancelled, is not owed.
#[tokio::test]
async fn a_draft_or_cancelled_bill_is_not_in_the_payables() -> Result<()> {
    for state in ["draft", "cancelled"] {
        let world = World::new().await?;
        let bill = format!(
            "bill_x,BILL/2024/0099,partner_bolt,2024-06-07,2024-07-07,TRY,60,60,{state},in_invoice,product_bolt,BOLT,1,60,0\n"
        );
        let preview = payable_check(&world, &bill).await?;
        assert_eq!(
            row(&preview, "opening", "2026-01-31")["outcome"],
            "would create",
            "{state}: {}",
            row(&preview, "opening", "partner_bolt")
        );
    }
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: draft: {"role":"opening","file":"opening.csv","row":0,"externalId":"partner_bolt","outcome":"would refuse","field":"partner","code":"erp_import.opening_diff","detail":"85|25"}
  left: String("would refuse")
 right: "would create"
```

- **Confidence:** high for a draft; the test stops at the draft, so the cancelled case is read only

### 17. A first question that is too long leaves an empty chat behind

- **Where:** `src/modules/livechat/src/chat/conversations.rs:110`
- **What happens:** The length of the first message is checked after the conversation and its channel are stored. A visitor who writes more than 2,000 characters is refused, but an empty conversation stays in the operators' list. Each new try adds another one and uses up one of the twenty new chats a minute.
- **Code:**

```
    .run()
    .await?;
if let Some(text) = tidy(input.text) {
    let text = checked_text(&text, 2000)?;
    write_message(handle, &channel, None, &text).await?;
    bump(handle, &id, &now, &company_id).await?;
```

- **Tried to refute:** The text box on the site has no maximum length (`src/apps/server/src/livechat.rs:164`). The test `a_refused_open_leaves_no_channel_behind` shows that a refused opening must leave nothing; it covers only the rate limit.
- **Fix size:** small: check the text before the write.
- **Proof:** RUN, the test fails.

  In `src/modules/livechat/tests/`:

```rust
/// A first question that is refused leaves no conversation behind.
#[tokio::test]
async fn a_refused_first_question_leaves_nothing() -> Result<()> {
    let (_db, handle, _owner) = world(None).await?;
    let refused = chat::open(
        &handle,
        Opening {
            text: Some("a".repeat(2001)),
            ..Opening::default()
        },
        Utc::now(),
    )
    .await;
    assert!(refused.is_err());
    assert_eq!(chat::conversations(&handle, None, None).await?.len(), 0);
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed
  left: 1
 right: 0
```

- **Confidence:** high

### 18. Site chats are routed to an account that is closed

- **Where:** `src/modules/livechat/src/parity.rs:461`
- **What happens:** A chat that asks for an expertise goes to the operator with that skill who has the fewest open chats. Whether the account can still sign in is not checked. A person who left has few open chats, so they are chosen first, and the chat is marked as theirs. No action takes a skill away, so it cannot be corrected on a screen.
- **Code:**

```
let mut best: Option<(i64, String)> = None;
for operator in operators {
    let open = open_chats(handle, &operator, company_id).await?;
    best = Some(match best {
        None => (open, operator),
```

- **Tried to refute:** Commit c81256d ("A closed account is offered for no work") fixed the same fault in other modules; this one was not touched. Other operators can still find the chat in the list, so it is not lost.
- **Fix size:** small: choose only among accounts that can sign in; an action to take a skill away is extra work.
- **Proof:** RUN, the test fails.

  In `src/modules/livechat/tests/`:

```rust
/// A chat is not given to an account that cannot sign in.
#[tokio::test]
async fn a_closed_account_is_given_no_chat() -> Result<()> {
    let (_db, handle, _owner) = world(None).await?;
    let burak = identity::create_user(
        &handle,
        NewUser {
            email: "burak@example.com".into(),
            name: "Burak".into(),
            role: Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    parity::add_expertise(
        &handle,
        NewExpertise {
            name: "Shipping".into(),
        },
    )
    .await?;
    parity::grant(
        &handle,
        Grant {
            operator: burak.id.clone(),
            expertise: "Shipping".into(),
        },
    )
    .await?;
    identity::set_state(&handle, "burak@example.com", UserState::Disabled).await?;
    let opened = chat::open_for(&handle, Opening::default(), Some("Shipping"), Utc::now()).await?;
    let routed: Option<String> = handle
        .conn()
        .query("SELECT VALUE routed FROM ONLY type::record('livechat_conversation', $id)")
        .bind(("id", opened.id))
        .await?
        .take(0)?;
    assert_eq!(routed, None, "routed to the closed account {}", burak.id);
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: routed to the closed account 01MB4CTMY4D2MG5T11KMKK8EW6
  left: Some("01MB4CTMY4D2MG5T11KMKK8EW6")
 right: None
```

- **Confidence:** high

### 19. A staff card drops the overdue jobs first and does not say that jobs are missing

- **Where:** `src/modules/work_orders/src/jobs.rs:681`, `src/modules/work_orders/surfaces/of_card.toml:18`
- **What happens:** The card shows 50 jobs, ordered by due day. A job with no due day sorts before every date, so for a person with 50 undated jobs the overdue ones are the ones cut off. The action answers `more: true`, but the screen has no part that shows it.
- **Code:**

```
"SELECT {FIELDS} FROM work_order
     WHERE type::record('app_user', $user) INSIDE people
       AND state IN ['open', 'in_progress', 'waiting'] {READ_AND}
     ORDER BY due_on, code LIMIT 51"
```

- **Tried to refute:** The test `a_card_says_when_fifty_jobs_are_not_all` checks the action's answer only; its title says that the card tells. The full list of work orders still has every job.
- **Fix size:** small: undated jobs last, and one text line shown when `more` is true.
- **Proof:** RUN, the test fails.

  In `src/modules/work_orders/tests/`:

```rust
/// The dated jobs are the ones a cut list must keep, the late ones first.
#[tokio::test]
async fn a_late_job_is_on_the_card_of_somebody_with_many() -> Result<()> {
    let ready = ready().await?;
    let user = ready.ada.actor().to_string();
    ready
        .handle
        .conn()
        .query(
            "FOR $n IN 1..=51 {
                 CREATE work_order SET code = 'A-' + type::string($n),
                     title = 'Some day', kind = 'general',
                     people = [type::record('app_user', $user)],
                     created_by = type::record('app_user', $user);
             };
             CREATE work_order SET code = 'LATE', title = 'Late', kind = 'general',
                 due_on = '2020-01-01',
                 people = [type::record('app_user', $user)],
                 created_by = type::record('app_user', $user);",
        )
        .bind(("user", user))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let card = xlarge_module_employees::actions::create(
        &ready.handle,
        ready.manager.actor(),
        serde_json::from_value(serde_json::json!({ "name": "Ada" })).expect("a card"),
    )
    .await?;
    xlarge_module_employees::actions::link_user(
        &ready.handle,
        serde_json::from_value(serde_json::json!({
            "id": card.id, "version": card.version, "user": ready.ada.actor(),
        }))
        .expect("a link"),
    )
    .await?;
    let shown = jobs::of_card(&ready.manager, &card.id).await?;
    let rows = shown["items"].as_array().expect("rows");
    assert!(
        rows.iter().any(|row| row["code"] == "LATE"),
        "the overdue job is not among the {} rows, more = {}",
        rows.len(),
        shown["more"]
    );
    Ok(())
}
```

Failing line:

```
the overdue job is not among the 50 rows, more = true
```

- **Confidence:** high; needs a person with more than 50 open jobs

### 20. An expertise can only be given by typing an internal account id

- **Where:** `src/modules/livechat/surfaces/rules.toml:128`, `src/modules/livechat/src/parity.rs:391`
- **What happens:** The field "Operator" on the chat rules screen is a free text box, but the action accepts only the internal id of the account. A name or an e-mail address is refused with "That person is not an account." No screen of this module shows the id, so the form cannot be used.
- **Code:**

```
id = "operator"
type = "Field"
parent = "grant"
field = "operator"
label = "livechat.field.operator"
input = "text"
```

- **Tried to refute:** Other screens choose a person from a list, for example `input = "record"` with `from = "work_orders.people"`. The refusal of an unknown account is tested and right; the missing choice is the fault.
- **Fix size:** small: a person picker that sends the id.
- **Proof:** RUN, the test fails.

  In `src/modules/livechat/tests/`:

```rust
/// The people's own search: an operator is named by the address they sign in with.
#[tokio::test]
async fn an_operator_is_granted_by_address() -> Result<()> {
    let (_db, handle, _owner) = world(None).await?;
    let granted = parity::grant(
        &handle,
        Grant {
            operator: "olga@example.com".into(),
            expertise: "Shipping".into(),
        },
    )
    .await;
    assert!(granted.is_ok(), "{granted:?}");
    Ok(())
}
```

Failing line:

```
Err(AppError { code: "livechat.no_such_operator", params: {}, field: Some("operator"), status: 400 })
```

- **Confidence:** high

### 21. Maintenance cost "until" a day counts work that was never done

- **Where:** `src/modules/equipment/src/reliability.rs:180`
- **What happens:** With only an "until" day filled in, the reliability screen also counts requests that are open or cancelled, because an empty done day sorts before every date. The number of requests is too high, and the cost of work still in progress is added. With a "from" day filled in, the same rows are left out.
- **Code:**

```
SELECT record::id(equipment) AS equipment, cost FROM maintenance_request
WHERE (($from ?? NONE) = NONE OR done_on >= $from)
  AND (($to ?? NONE) = NONE OR done_on <= $to) {};
```

- **Tried to refute:** The comment on the function says "between two days the work was done". With no day at all, counting everything is on purpose and tested.
- **Fix size:** small: also ask for a done day when "until" is given.
- **Proof:** RUN, the test fails.

  In `src/modules/equipment/tests/`:

```rust
/// Up to a day counts work done up to that day, not work never done.
#[tokio::test]
async fn an_until_day_counts_only_work_done() -> Result<()> {
    let (handle, _) = ready().await?;
    pump_and_seal(&handle).await?;
    actions::create_request(
        &handle,
        from::<NewRequest>(json!({ "equipment": "PUMP", "title": "Still open" })),
    )
    .await?;
    let lines = reliability::lines(
        &handle,
        at(0),
        at(100),
        None,
        Some("2026-01-31".into()),
        None,
    )
    .await?;
    let pump = lines.iter().find(|line| line.code == "PUMP").expect("pump");
    assert_eq!(pump.requests, 0, "open work counted as done by January");
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: open work counted as done by January
  left: 1
 right: 0
```

- **Confidence:** high

### 22. Archiving a part takes its past cost out of the machine's total

- **Where:** `src/modules/equipment/src/reliability.rs:176`
- **What happens:** The column "with parts" adds the cost of every part below an instrument. Archived instruments are not read, so once a worn part is replaced and archived, everything spent on it, and on the parts below it, is gone from the total of the machine.
- **Code:**

```
"SELECT record::id(id) AS id, code, name,
        IF parent = NONE THEN NONE ELSE record::id(parent) END AS parent
 FROM equipment WHERE (archived = false OR record::id(id) = ($only ?? '')) {}
```

- **Tried to refute:** The file says the total is "again with every part below it in the tree", without an exception, and the help says that the maintenance work of an archived instrument stays on record. Hiding the archived line itself is reasonable; the total is the problem.
- **Fix size:** small: read archived instruments for the tree, and leave them out of the lines only.
- **Proof:** RUN, the test fails.

  In `src/modules/equipment/tests/`:

```rust
/// What a part cost stays in its parent's total when the part is archived.
#[tokio::test]
async fn an_archived_part_keeps_its_cost_in_the_total() -> Result<()> {
    let (handle, _) = ready().await?;
    let seal = pump_and_seal(&handle).await?;
    let job = actions::create_request(
        &handle,
        from::<NewRequest>(json!({ "equipment": "SEAL", "title": "Seal job" })),
    )
    .await?;
    actions::move_request(
        &handle,
        from::<Moving>(json!({ "id": job.id, "state": "in_progress" })),
        "2026-10-08",
    )
    .await?;
    actions::move_request(
        &handle,
        from::<Moving>(json!({ "id": job.id, "state": "done", "cost": "49.50" })),
        "2026-10-08",
    )
    .await?;
    let total = |lines: Vec<xlarge_module_equipment::model::Line>| {
        lines
            .into_iter()
            .find(|line| line.code == "PUMP")
            .expect("pump")
            .cost_with_parts
    };
    let before = total(reliability::lines(&handle, at(0), at(100), None, None, None).await?);
    assert_eq!(before, n("49.50"));
    let seal = actions::get(&handle, &seal.id).await?;
    actions::set_archived(
        &handle,
        At {
            id: seal.id.clone(),
            version: seal.version,
        },
        true,
    )
    .await?;
    let after = total(reliability::lines(&handle, at(0), at(100), None, None, None).await?);
    assert_eq!(after, before, "the total after the part is archived");
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: the total after the part is archived
  left: 0
 right: 49.5
```

- **Confidence:** medium: the behaviour is proved; the owner may have wanted it

### 23. The 501st message in a chat is kept but answered as refused

- **Where:** `src/modules/livechat/src/chat/conversations.rs:353`, `src/modules/livechat/src/chat/messages.rs:112`
- **What happens:** A chat with more than 500 messages is refused when it is read. Writing does not look at this limit: the message is stored and then the read that builds the answer fails. The visitor or operator sees an error and sends the same words again. From then on the operator cannot open the chat, and closing it also answers an error.
- **Code:**

```
// A chat past the cap is refused, not cut off in silence.
if messages.len() > MESSAGE_CAP || (more.is_some() && messages.len() == MESSAGE_CAP) {
    return Err(AppError::new("livechat.too_many").on_field("messages"));
}
```

- **Tried to refute:** The refusal on reading is on purpose (`a_long_chat_follows_the_message_cursor_until_the_cap`). Storing words and then reporting an error is not covered by that test.
- **Fix size:** medium: refuse before the write, or show the newest messages with a note.
- **Proof:** RUN, the test fails.

  In `src/modules/livechat/tests/`:

```rust
/// Words answered as refused are not kept.
#[tokio::test]
async fn words_past_the_cap_are_not_kept_and_refused() -> Result<()> {
    let (_db, handle, _owner) = world(None).await?;
    let opened = chat::open(&handle, Opening::default(), Utc::now()).await?;
    let channel: Option<String> = handle
        .conn()
        .query(
            "SELECT VALUE record::id(channel) FROM ONLY type::record('livechat_conversation', $id)",
        )
        .bind(("id", opened.id.clone()))
        .await?
        .take(0)?;
    let channel = channel.expect("a channel");
    for n in 0..chat::MESSAGE_CAP {
        xlarge_platform::talk::write_channel_as_visitor(&handle, &channel, &format!("line {n}"))
            .await?;
    }
    let said = chat::say(&handle, &opened.token, "one more", Utc::now()).await;
    let kept: Option<i64> = handle
        .conn()
        .query("RETURN count(SELECT id FROM channel_message WHERE text = 'one more')")
        .await?
        .take(0)?;
    assert_eq!(
        said.is_ok(),
        kept == Some(1),
        "answer {:?}, kept {kept:?}",
        said.map(|_| ())
    );
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: answer Err(AppError { code: "livechat.too_many", params: {}, field: Some("messages"), status: 400 }), kept Some(1)
  left: false
 right: true
```

- **Confidence:** high for a visitor's message; the operator's reply and the close are read only

### 24. Two searches do not find a name that starts with İ

- **Where:** `src/modules/personnel/src/annual_leave.rs:329`, `src/modules/livechat/src/chat/conversations.rs:383`
- **What happens:** The person picker for annual leave and the search in the site chats compare with plain lower case. "İ" becomes an "i" with an extra mark, so "irem" does not find "İrem". The rest of the product uses `fold_key`, which finds it.
- **Code:**

```
.filter(|row| {
    searched
        .as_ref()
        .is_none_or(|query| row.name.to_lowercase().contains(query))
```

- **Tried to refute:** Commit ded65fa ("Every search box answers what was typed") fixed this kind of fault elsewhere; these two filter in Rust and kept the old comparison.
- **Fix size:** small: `xlarge_platform::i18n::fold_key` on both sides.
- **Proof:** RUN, the test fails.

  In `src/modules/personnel/tests/`:

```rust
#[tokio::test]
async fn the_person_picker_answers_what_was_typed() -> Result<()> {
    let ready = ready(Some("2020-01-01"), Some("1990-01-01")).await?;
    let all = accrual::annual_people(&ready.manager, &Page::default()).await?;
    assert_eq!(all.rows.len(), 1);
    let name = all.rows[0].name.clone();
    let page = Page {
        query: Some("irem".into()),
        ..Page::default()
    };
    let found = accrual::annual_people(&ready.manager, &page).await?;
    assert_eq!(found.rows.len(), 1, "{name:?} searched by irem");
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: "İrem Şahin" searched by irem
  left: 0
 right: 1
```

  In `src/modules/livechat/tests/`:

```rust
/// A visitor is found by the name as it is typed.
#[tokio::test]
async fn a_visitor_is_found_without_the_dotted_capital() -> Result<()> {
    let (_db, handle, _owner) = world(None).await?;
    chat::open(
        &handle,
        Opening {
            name: Some("İrem".into()),
            ..Opening::default()
        },
        Utc::now(),
    )
    .await?;
    let found = chat::conversations(&handle, None, Some("irem".into())).await?;
    assert_eq!(found.len(), 1, "İrem searched by irem");
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: İrem searched by irem
  left: 0
 right: 1
```

- **Confidence:** high

### 25. A workbook with a number such as 2.375 is refused as a whole

- **Where:** `src/modules/erp_import/src/xlsx.rs:53`, `src/modules/erp_import/src/xls.rs:131`, `src/modules/erp_import/src/sheet.rs:244`
- **What happens:** In a text file "2.375" can mean two things and is refused on purpose. A workbook stores the number itself, so there is only one reading. The import sends workbook numbers through the text rule all the same. One quantity or price with exactly three decimals, for example 2.375 kg, stops the whole file with `imports.number_two_ways`.
- **Code:**

```
// A point is the decimal mark: the XML stores a number that way.
sheet::finish(headers, rows, b',')
```

```
if delimiter == b',' {
    if cell.matches('.').count() == 1 && groups_thousands(cell) {
        return Err(AppError::new("imports.number_two_ways"));
    }
```

- **Tried to refute:** The comment beside the call says that a point is the decimal mark in the stored number, so nothing is unclear there. For CSV the refusal is right.
- **Fix size:** small: skip the check for numbers a workbook stored.
- **Proof:** RUN, the test fails.

  In `src/modules/erp_import/tests/`:

```rust
/// A number a workbook stores has one reading: 2.375 is two and three eighths.
#[test]
fn a_stored_number_with_three_places_is_read() {
    let sheet = "<worksheet><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Quantity</t></is></c></row>\
<row r=\"2\"><c r=\"A2\"><v>2.375</v></c></row></sheetData></worksheet>";
    let table = xlarge_module_erp_import::read("stock.xlsx", &workbook("<styleSheet/>", sheet));
    let table = table.expect("a workbook with one number");
    assert_eq!(table.rows, vec![vec!["2.375".to_string()]]);
}
```

Failing line:

```
a workbook with one number: AppError { code: "imports.number_two_ways", params: {}, field: None, status: 400 }
```

- **Confidence:** high for .xlsx; .xls is read only

### 26. An amount in a currency format with red negatives is read as a day

- **Where:** `src/modules/erp_import/src/sheet.rs:436`
- **What happens:** A cell counts as a day when its format holds the letters "d" and "y" anywhere. The format `#,##0.00\ [$TRY];[Red]\-#,##0.00\ [$TRY]` holds both, in "Red" and in "TRY". The amount 1250 is then read as 1903-06-03, and the row is refused as not a number.
- **Code:**

```
}
let Some(custom) = custom else {
    return false;
};
let lower = custom.to_ascii_lowercase();
lower.contains('d') && lower.contains('y')
```

- **Tried to refute:** Text in brackets and quotes is no date code, and nothing takes it out first. The row is refused, so no wrong amount is written. How often such a format occurs in real exports is not known.
- **Fix size:** small: leave out text in brackets and quotes before looking for the letters.
- **Proof:** RUN, the test fails.

  In `src/modules/erp_import/tests/`:

```rust
/// Money shown with its currency and red negatives is money, not a day.
#[test]
fn a_currency_format_is_not_a_day() {
    let styles = "<styleSheet><numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"#,##0.00\\ [$TRY];[Red]\\-#,##0.00\\ [$TRY]\"/></numFmts>\
<cellXfs count=\"1\"><xf numFmtId=\"164\"/></cellXfs></styleSheet>";
    let sheet = "<worksheet><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Total</t></is></c></row>\
<row r=\"2\"><c r=\"A2\" s=\"0\"><v>1250</v></c></row></sheetData></worksheet>";
    let table = xlarge_module_erp_import::read("sales.xlsx", &workbook(styles, sheet));
    let table = table.expect("a workbook with one amount");
    assert_eq!(table.rows, vec![vec!["1250".to_string()]]);
}
```

Failing line:

```
assertion `left == right` failed
  left: [["1903-06-03"]]
 right: [["1250"]]
```

- **Confidence:** medium: proved, but rare

### 27. Saying "done" twice moves the maintenance plan on a second time

- **Where:** `src/modules/equipment/src/actions/maintenance.rs:204`
- **What happens:** A request that is already done accepts "done" again, or a move to another done stage. The day it was done does not change, but the plan's next due day is counted again from today. Service done on 1 January with a 30-day interval was due on 31 January; a second "done" on 20 January makes it 19 February.
- **Code:**

```
let next_due = match (&now.plan, to.as_str()) {
    (Some(plan_id), "done") => {
        let plan = plan(handle, plan_id).await?;
        Some((plan_id.clone(), days_after(today, plan.interval_days)?))
    }
```

- **Tried to refute:** The picker on the move screen lists only open requests, so this needs the API or a second screen left open. The help says that the next due day counts from the day the work was done.
- **Fix size:** small: move the plan only when the request was not done before.
- **Proof:** RUN, the test fails.

  In `src/modules/equipment/tests/`:

```rust
/// Work already done does not push its plan on when it is said to be done again.
#[tokio::test]
async fn done_twice_moves_the_plan_once() -> Result<()> {
    let (handle, _) = ready().await?;
    pump_and_seal(&handle).await?;
    let plan = actions::create_plan(
        &handle,
        from::<NewPlan>(json!({ "equipment": "PUMP", "title": "Service",
                                "intervalDays": 30, "nextDueOn": "2026-01-01" })),
    )
    .await?;
    let job: Option<String> = handle
        .conn()
        .query(
            "CREATE maintenance_request:service SET title = 'Service', kind = 'preventive',
                 equipment = (SELECT VALUE id FROM equipment WHERE code = 'PUMP')[0],
                 plan = type::record('maintenance_plan', $plan), due_on = '2026-01-01'
             RETURN VALUE record::id(id)",
        )
        .bind(("plan", plan.id.clone()))
        .await?
        .take(0)?;
    let job = job.expect("the plan's work");
    actions::move_request(
        &handle,
        from::<Moving>(json!({ "id": job, "state": "in_progress" })),
        "2026-01-01",
    )
    .await?;
    let done = || from::<Moving>(json!({ "id": job, "state": "done" }));
    actions::move_request(&handle, done(), "2026-01-01").await?;
    let first = actions::plan(&handle, &plan.id).await?.next_due_on;
    assert_eq!(first, "2026-01-31");
    let _ = actions::move_request(&handle, done(), "2026-01-20").await;
    let second = actions::plan(&handle, &plan.id).await?.next_due_on;
    assert_eq!(second, first, "the plan after done is said a second time");
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed: the plan after done is said a second time
  left: "2026-02-19"
 right: "2026-01-31"
```

- **Confidence:** medium: proved, but hard to reach on a screen

### 28. Work opened from a fault has no stage

- **Where:** `src/modules/equipment/src/faults.rs:302`
- **What happens:** A request made by hand starts on the first stage. A request opened from a fault is created without one, so its stage is empty until somebody moves it.
- **Code:**

```
CREATE type::record('maintenance_request', $id) SET
    company = type::record('company', $company),
    equipment = $f.equipment, title = $f.title,
    description = $f.description, kind = 'corrective',
    priority = { low: 'low', medium: 'normal', high: 'high',
                 critical: 'urgent' }[$f.severity] ?? 'normal',
```

- **Tried to refute:** The state is right ("new"), and the first move sets a stage. The other way to create a request sets the stage explicitly (`src/modules/equipment/src/actions/maintenance.rs:50`).
- **Fix size:** small: set the first stage here too.
- **Proof:** RUN, the test fails.

  In `src/modules/equipment/tests/`:

```rust
/// Work opened from a fault stands on the first stage, as other work does.
#[tokio::test]
async fn work_opened_from_a_fault_has_a_stage() -> Result<()> {
    let (handle, me) = ready().await?;
    pump_and_seal(&handle).await?;
    let plain = actions::create_request(
        &handle,
        from::<NewRequest>(json!({ "equipment": "PUMP", "title": "By hand" })),
    )
    .await?;
    assert!(plain.stage.is_some());
    let fault = faults::report(
        &handle,
        &me,
        from::<NewFault>(json!({ "title": "It leaks", "equipment": "PUMP" })),
    )
    .await?;
    let fault = faults::open_request(
        &handle,
        At {
            id: fault.id.clone(),
            version: fault.version,
        },
    )
    .await?;
    let made = actions::request(&handle, fault.request.as_deref().expect("work")).await?;
    assert_eq!(made.stage, plain.stage);
    Ok(())
}
```

Failing line:

```
assertion `left == right` failed
  left: None
 right: Some("new")
```

- **Confidence:** high

### 29. Closed jobs and resolved faults still offer their fields for editing

- **Where:** `src/modules/work_orders/surfaces/order.toml:249`, `src/modules/equipment/surfaces/fault.toml:124`
- **What happens:** The card of a closed or cancelled job, and of a resolved fault, still lets a person click and change title, priority or description. The save is then refused (`work_orders.final`, `equipment.fault_closed`), after the person typed the text.
- **Code:**

```
id = "card"
type = "Detail"
parent = "root"
record = "/job"
update = "work_orders.update"
```

- **Tried to refute:** The buttons on the same two screens are hidden with `when`. The announcement screen already has an editable and a read-only card for this case. Nothing wrong is stored.
- **Fix size:** small: a read-only card when the record is closed.
- **Proof:** read only, no test was run. The fault is in the screen description, and the refusal is visible in the code.
- **Confidence:** high that the fields are offered; low impact

### 30. Finished maintenance work is on no list

- **Where:** `src/modules/equipment/src/actions/maintenance.rs:267`, `src/modules/equipment/surfaces/requests.toml:9`
- **What happens:** The list of maintenance work leaves out done and cancelled requests unless `includeClosed` is sent. No screen sends it, so finished work, its day and its cost cannot be looked up in the list.
- **Code:**

```
if !include_closed {
    filter.push("state IN ['new', 'in_progress']");
}
```

- **Tried to refute:** Searched the web client and every screen of the module for `includeClosed`: it is only in the server code. The cost totals remain visible on the reliability screen.
- **Fix size:** small: a filter on the list, as the instrument list has for archived ones.
- **Proof:** read only, no test was run. It is a control that is missing, not a wrong value.
- **Confidence:** medium: it may be a gap that is known

## What was read

### invoice

Read in full: the README, the schema, `src/` apart from what is named next, the surfaces and the English help. Not read in full: `src/actions/definitions.rs` and `support.rs`, the allocation test files under `src/allocation/`, the end of `src/ubl/before.rs`, most test bodies (their names were read, and the bodies near each finding), the translations, and the later part of the module contract. Callers read only where they use the invoice module: bank suggestions, accounting profitability, dealers, customer portal, payment's prepayment step. Point of sale and purchase were not read.

### _template, communication, country, equipment, erp_import, livechat, personnel, work_orders

Read in full: `src/`, `schema.surql`, `extends.surql`, `module.toml`, `surfaces/` and the English help of _template, communication, country, equipment, erp_import, livechat, personnel and work_orders; and the part of `src/apps/server/src/livechat.rs` that draws the site chat.

Not read in full:

- Tests: in equipment, erp_import, livechat, personnel and work_orders the names of the tests were read, and in full only those that touch a finding.
- German and Turkish help and dictionaries: only single lines.
- `docs/module-contract.md`: the first part only.
- Callers in other modules: only those that a finding needed.

Tests: every test quoted above was run and fails at the quoted line. The two findings marked "read only" have no test. No other test of these modules was run.

## Dropped

### invoice

- Order picker and customer list limits (500 and 200): already known, not reported again.
- An advance paid after the final draft exists is not deducted: an order waiting for its advance is not confirmed, so in the ordinary path it cannot be invoiced first.
- Counter sales in `sold`: `to_post` leaves them out because the counter posts them itself, so the revenue is in the ledger once.
- Peppol file without a buyer reference: pinned by a test (`!peppol.contains("BuyerReference")`), so deliberate.
- A bad customer e-mail failing an issue after it is written: the partner record refuses such an address first.
- `set_autopost` accepts a past day and does not say when another change got in first: low, and the draft is only posted at the next run; not proved.
- A salesperson's month ignores price notes: the README only speaks of what came back; may be meant.
- The printed page shows what is open only with withholding: a comment says so.
- No screen control for removing a line, sending, price notes, rounding or payment terms: a gap, not a wrong result.
- Bank suggestions depend on the order of open receivables: no, they are sorted by score.

### _template, communication, country, equipment, erp_import, livechat, personnel, work_orders

- `communication.partner_mails` stops at 50 and `sms_opt_outs` at 2,000 without a word: small lists, no screen uses them.
- SMS "configured" with no sender named: a setting without a sender cannot be stored at all (see the finding on SMS settings).
- Sending to many numbers stops at the first refusal: the ones already sent are counted; what is wanted is not written down.
- `use_part` in equipment takes the stock first and writes the part line in a second step: a fault between the two is possible, but it could not be shown.
- The "plan due soon" notice also counts archived instruments: read only, low impact.
- Taking a person off a job is refused when their account was deleted: rare, not proved.
- "Start" and "Ask to close" are shown to operators who are not on the job: the server refuses, low impact.
- Rules for the chat button cannot be removed on the screen, and paths are compared by letter case: small, no wrong result shown.
- A recorded reply (`.json`) with `false` or a list in a cell is refused: the screen does not offer this file kind.
- Two operators replying or closing at the same time, and the bot step being pressed twice: the version check and the gate hold.
- Personnel cards are shared by all companies: this is listed as intended.
- Annual leave entitlement, missed days and the history list: read, no fault found.
- country and _template: read, nothing found.
