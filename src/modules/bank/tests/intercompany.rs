//! Company A pays company B's supplier invoice from A's bank (spec 189).
//! One intercompany entry pair, unique on the payment, reconciled on both sides.

use rust_decimal::Decimal;
use xlarge_module_bank::intercompany;
use xlarge_module_bank::model::{NewAccount, NewIntercompanyPayment};
use xlarge_module_purchase::model::{NewOrder, NewSupplierInvoice};
use xlarge_module_purchase::published::IntercompanyPay;
use xlarge_module_purchase::{orders, payments, supplier_invoices};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

fn d(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a number")
}

struct World {
    db: Db,
    files: Store,
    handle: Handle,
    user: String,
}

async fn ready() -> Result<World> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-11-16T09:00:00Z").expect("an instant"));
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("Europe/Istanbul".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_uom::actions::seed(&handle).await?;
    xlarge_module_tax::migrate(&handle).await?;
    xlarge_module_tax::actions::seed(&handle).await?;
    xlarge_module_currency::migrate(&handle).await?;
    xlarge_module_currency::actions::seed(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_invoice::migrate(&handle).await?;
    xlarge_module_purchase::migrate(&handle).await?;
    xlarge_module_purchase::seed(&handle).await?;
    xlarge_platform::company_partner::wire(&xlarge_module_invoice::company_partner::MAKER);
    xlarge_module_accounting::migrate(&handle).await?;
    xlarge_module_accounting::ledger::seed(&handle).await?;
    xlarge_module_accounting::posting::seed(&handle).await?;
    xlarge_module_bank::migrate(&handle).await?;
    xlarge_platform::entitlement::grant(&db, "acme", "accounting", None, None).await?;
    xlarge_platform::entitlement::grant(&db, "acme", "purchase", None, None).await?;
    xlarge_platform::entitlement::grant(&db, "acme", "bank", None, None).await?;

    let files = Store::in_memory();
    let owner_user = identity::create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "owner@example.com", "a long enough password").await?;
    let owner = Ctx::open(&db, &files, "acme", &grant.token).await?;
    let session = owner.principal().session.clone();
    identity::add_company(
        &handle,
        session.as_deref(),
        &owner_user.id,
        &["the".to_string()],
        Some("the"),
        "south",
        "South",
    )
    .await?;
    xlarge_module_invoice::company_partner::ensure_all(&handle).await?;
    Ok(World {
        db,
        files,
        handle,
        user: owner_user.id,
    })
}

async fn in_company(world: &World, company: &str) -> Result<Ctx> {
    let grant =
        identity::sign_in(&world.handle, "owner@example.com", "a long enough password").await?;
    let ctx = Ctx::open(&world.db, &world.files, "acme", &grant.token).await?;
    let session = ctx.principal().session.clone().expect("a session");
    identity::set_current_company(&world.handle, &session, &ctx.principal().user, company).await?;
    Ctx::open(&world.db, &world.files, "acme", &grant.token).await
}

async fn post_due(ctx: &Ctx) -> Result<xlarge_module_accounting::posting::Ran> {
    let mut response = ctx
        .handle()
        .conn()
        .query("SELECT VALUE payload FROM _outbox WHERE name = 'books.entry_due'")
        .await?;
    let payloads: Vec<serde_json::Value> = response.take(0)?;
    for payload in payloads {
        xlarge_module_accounting::intake::keep(ctx, &payload).await?;
    }
    xlarge_module_accounting::posting::run(ctx).await
}

async fn journal_of(handle: &Handle, document: &str) -> Result<(String, String)> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(company) AS company, journal FROM journal_entry \
             WHERE document = $document AND source = 'posting' AND (ledger ?? 'VUK') = 'VUK'",
        )
        .bind(("document", document.to_string()))
        .await?;
    let rows: Vec<serde_json::Value> = response.take(0)?;
    let row = rows
        .first()
        .ok_or_else(|| AppError::not_found("accounting.no_such_entry"))?;
    Ok((
        row["company"].as_str().unwrap_or_default().to_string(),
        row["journal"].as_str().unwrap_or_default().to_string(),
    ))
}

async fn lines_of(
    handle: &Handle,
    document: &str,
) -> Result<Vec<(String, Decimal, Decimal, Option<String>)>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM journal_entry \
             WHERE document = $document AND source = 'posting' AND (ledger ?? 'VUK') = 'VUK'",
        )
        .bind(("document", document.to_string()))
        .await?;
    let id: Option<String> = response.take(0)?;
    let entry = xlarge_module_accounting::ledger::entry(handle, &id.unwrap_or_default()).await?;
    Ok(entry
        .lines
        .into_iter()
        .map(|line| (line.account, line.debit, line.credit, line.partner))
        .collect())
}

async fn posted_count(handle: &Handle, document: &str) -> Result<u64> {
    let mut response = handle
        .conn()
        .query(
            "SELECT count() AS n FROM journal_entry \
             WHERE document = $document AND source = 'posting' AND (ledger ?? 'VUK') = 'VUK' GROUP ALL",
        )
        .bind(("document", document.to_string()))
        .await?;
    let rows: Vec<serde_json::Value> = response.take(0)?;
    Ok(rows.first().and_then(|row| row["n"].as_u64()).unwrap_or(0))
}

#[tokio::test]
async fn company_a_pays_company_bs_supplier_invoice_from_its_bank_once() -> Result<()> {
    let world = ready().await?;
    let south = in_company(&world, "south").await?;
    assert_eq!(south.current_company().as_deref(), Some("south"));
    let supplier = xlarge_module_partners::actions::create(
        &world.handle,
        serde_json::from_value(serde_json::json!({ "name": "Mill", "kind": "supplier" }))
            .expect("a supplier"),
    )
    .await?
    .id;
    let order = orders::create(
        &south,
        NewOrder {
            partner: supplier.clone(),
            currency: None,
            note: None,
        },
    )
    .await?;
    world
        .handle
        .conn()
        .query(
            "UPDATE type::record('purchase_order', $id) SET \
                 dropship = true, version = version + 1",
        )
        .bind(("id", order.row.id.clone()))
        .await?
        .check()?;
    let day = south.today().to_string();
    let bill = supplier_invoices::enter(
        &south,
        NewSupplierInvoice {
            id: order.row.id,
            number: "SUP-189-SOUTH".into(),
            day: day.clone(),
            net: Some(Some(d("100"))),
            vat: Some(Some(d("20"))),
        },
    )
    .await?;
    post_due(&south).await?;
    let (bill_company, bill_journal) =
        journal_of(&world.handle, &format!("supplier_invoice:{}:cost", bill.id)).await?;
    assert_eq!(bill_company, "south");
    assert_eq!(bill_journal, "purchase");

    let same = xlarge_module_purchase::published::pay_intercompany(
        &south,
        IntercompanyPay {
            payer_company: "south".into(),
            bank_account: "not-a-bank".into(),
            ledger_account: "102".into(),
            currency: "TRY".into(),
            invoice: bill.id.clone(),
            amount: d("1"),
            paid_on: day.clone(),
            reference: None,
        },
    )
    .await;
    assert_eq!(
        same.expect_err("the invoice is already south's").code,
        "purchase.not_another_company"
    );

    let north = in_company(&world, "the").await?;
    let account = xlarge_module_bank::banking::add_account(
        &north,
        NewAccount {
            name: "North bank".into(),
            bank: "Ziraat".into(),
            iban: "TR330006100519786457841326".into(),
            currency: None,
            ledger_account: "102".into(),
        },
    )
    .await?;
    let paid = intercompany::pay(
        &north,
        NewIntercompanyPayment {
            account: account.id.clone(),
            invoice: bill.id.clone(),
            amount: d("120"),
            paid_on: day,
            reference: Some("IC-189".into()),
        },
    )
    .await?;
    assert!(paid.reconciled);
    assert_eq!(paid.company, "the");
    assert_eq!(paid.bill_company, "south");
    post_due(&north).await?;

    let theirs = identity::company_of(&world.handle, "south")
        .await?
        .partner
        .expect("company B has a partner");
    let (payer_company, payer_journal) = journal_of(&world.handle, &paid.payer_document).await?;
    assert_eq!(
        (payer_company.as_str(), payer_journal.as_str()),
        ("the", "bank")
    );
    let payer_lines = lines_of(&world.handle, &paid.payer_document).await?;
    assert_eq!(
        payer_lines,
        vec![
            ("136".into(), d("120"), d("0"), Some(theirs)),
            ("102".into(), d("0"), d("120"), None),
        ]
    );
    let (bill_side, bill_side_journal) = journal_of(&world.handle, &paid.bill_document).await?;
    assert_eq!(
        (bill_side.as_str(), bill_side_journal.as_str()),
        ("south", "purchase")
    );
    let bill_lines = lines_of(&world.handle, &paid.bill_document).await?;
    assert_eq!(
        bill_lines,
        vec![
            ("320".into(), d("120"), d("0"), Some(supplier.clone())),
            ("336".into(), d("0"), d("120"), None),
        ]
    );
    assert_eq!(payer_lines[0].1, bill_lines[1].2);

    let settled = payments::settled(north.handle(), &bill.id).await?;
    assert_eq!(settled.open, d("0"));
    assert_eq!(settled.paid, d("120"));
    assert_eq!(posted_count(&world.handle, &paid.payer_document).await?, 1);
    assert_eq!(posted_count(&world.handle, &paid.bill_document).await?, 1);

    let idle = post_due(&north).await?;
    assert_eq!(idle.posted, 0);
    assert_eq!(posted_count(&world.handle, &paid.payer_document).await?, 1);
    assert_eq!(posted_count(&world.handle, &paid.bill_document).await?, 1);

    let again = intercompany::pay(
        &north,
        NewIntercompanyPayment {
            account: account.id.clone(),
            invoice: bill.id.clone(),
            amount: d("1"),
            paid_on: north.today().to_string(),
            reference: None,
        },
    )
    .await;
    assert_eq!(
        again.expect_err("nothing is open").code,
        "purchase.pays_more_than_open"
    );

    let duplicate = world
        .handle
        .conn()
        .query(
            "CREATE intercompany_payment SET
                 company = type::record('company', 'the'),
                 invoice = type::record('purchase_invoice', $invoice),
                 bank_account = $bank,
                 ledger_account = '102',
                 amount = 1,
                 paid_on = $day,
                 supplier = type::record('partner', $supplier),
                 bill_company = type::record('company', 'south'),
                 counterparty = type::record('partner', $counterparty),
                 created_by = type::record('app_user', $by),
                 payer_document = $payer_document,
                 bill_document = $payer_document + ':copy'",
        )
        .bind(("invoice", bill.id))
        .bind(("bank", account.id))
        .bind(("day", north.today().to_string()))
        .bind(("supplier", supplier))
        .bind(("counterparty", paid.counterparty))
        .bind(("by", world.user))
        .bind(("payer_document", paid.payer_document))
        .await?
        .check();
    let err = AppError::from(duplicate.expect_err("the payment's document is unique"));
    assert_eq!(err.code, "db.duplicate");
    assert_eq!(
        err.params.get("index").map(String::as_str),
        Some("intercompany_payment_once")
    );
    Ok(())
}
