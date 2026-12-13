//! Spec 203 round 2: accrued orders post once and reverse exactly in both ledgers.

use rust_decimal::Decimal;
use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_module_accounting::accrued::{
    self, Currency, Direction, LineKind, OrderState, Preview, SourceLine, SourceOrder,
};
use xlarge_module_accounting::{ledger, posting};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::{identity, tenant};

struct World {
    handle: Handle,
    ctx: Ctx,
}

async fn ready() -> Result<World> {
    let db = Db::in_memory().await?;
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
    xlarge_module_tax::migrate(&handle).await?;
    xlarge_module_accounting::migrate(&handle).await?;
    ledger::seed(&handle).await?;
    posting::seed(&handle).await?;
    let ctx = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    Ok(World { handle, ctx })
}

fn preview(direction: Direction) -> Preview {
    let lines = vec![
        SourceLine {
            id: "line1".into(),
            position: 1,
            description: "First".into(),
            kind: LineKind::Standard,
            fulfilled: Decimal::from(2),
            invoiced: Decimal::ZERO,
            returned: Decimal::ZERO,
            unit_price: Decimal::from(5),
            discount: Decimal::ZERO,
            credited: Decimal::ZERO,
        },
        SourceLine {
            id: "line2".into(),
            position: 2,
            description: "Second".into(),
            kind: LineKind::Standard,
            fulfilled: Decimal::from(2),
            invoiced: Decimal::ZERO,
            returned: Decimal::ZERO,
            unit_price: Decimal::from(5),
            discount: Decimal::ZERO,
            credited: Decimal::ZERO,
        },
    ];
    accrued::preview(
        direction,
        vec![SourceOrder {
            id: "order1".into(),
            code: "ORDER-1".into(),
            direction,
            state: OrderState::Confirmed,
            company: "the".into(),
            version: 4,
            currency: Currency {
                code: "TRY".into(),
                places: 2,
            },
            rate: Decimal::ONE,
            lines,
        }],
        Currency {
            code: "TRY".into(),
            places: 2,
        },
    )
    .expect("preview")
}

#[derive(Debug, Clone, PartialEq, Deserialize, SurrealValue)]
struct Analytic {
    account: String,
    kurus: i64,
}

#[derive(Debug, Clone, PartialEq, Deserialize, SurrealValue)]
struct StoredLine {
    account: String,
    debit: Decimal,
    credit: Decimal,
    note: Option<String>,
    analytic: Option<Vec<Analytic>>,
}

#[derive(Debug, Clone, Deserialize, SurrealValue)]
struct StoredEntry {
    id: String,
    day: String,
    ledger: String,
    base: Option<String>,
    posting: Option<String>,
    document: Option<String>,
    reverses: Option<String>,
    lines: Vec<StoredLine>,
}

async fn entries(handle: &Handle) -> Result<Vec<StoredEntry>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, day, ledger ?? 'VUK' AS ledger,
                 IF base = NONE THEN NONE ELSE record::id(base) END AS base,
                 posting, document,
                 IF reverses = NONE THEN NONE ELSE record::id(reverses) END AS reverses,
                 array::map(lines, |$line| {
                     account: $line.account.code, debit: $line.debit, credit: $line.credit,
                     note: $line.note ?? NONE, analytic: $line.analytic ?? NONE
                 }) AS lines
             FROM journal_entry ORDER BY id",
        )
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)
}

fn entry<'a>(rows: &'a [StoredEntry], id: &str) -> &'a StoredEntry {
    rows.iter().find(|row| row.id == id).expect("entry")
}

fn mirror<'a>(rows: &'a [StoredEntry], id: &str) -> &'a StoredEntry {
    rows.iter()
        .find(|row| row.ledger == "TFRS_IFRS" && row.base.as_deref() == Some(id))
        .expect("mirror")
}

fn assert_reversal(accrual: &StoredEntry, reversal: &StoredEntry) {
    assert_eq!(reversal.reverses.as_deref(), Some(accrual.id.as_str()));
    assert_eq!(reversal.lines.len(), accrual.lines.len());
    for (source, mirrored) in accrual.lines.iter().zip(&reversal.lines) {
        assert_eq!(mirrored.account, source.account);
        assert_eq!(mirrored.debit, source.credit);
        assert_eq!(mirrored.credit, source.debit);
        assert_eq!(mirrored.note, source.note);
        assert_eq!(mirrored.analytic, source.analytic);
    }
}

async fn count(handle: &Handle, table: &str) -> Result<u64> {
    let mut response = handle
        .conn()
        .query(format!("SELECT count() AS n FROM {table} GROUP ALL"))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let row: Option<serde_json::Value> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(row.and_then(|row| row["n"].as_u64()).unwrap_or(0))
}

#[tokio::test]
async fn sale_posts_balanced_pairs_and_an_exact_next_day_reversal() -> Result<()> {
    let world = ready().await?;
    let preview = preview(Direction::Sale);
    assert_eq!(preview.total_minor, 2000);
    let posted = accrued::post(
        &world.ctx,
        &preview,
        preview.clone(),
        "2026-01-31",
        "general",
    )
    .await?;
    assert_eq!(posted.day, "2026-01-31");
    assert_eq!(posted.reversal_day, "2026-02-01");

    let rows = entries(&world.handle).await?;
    assert_eq!(rows.len(), 4);
    let accrual = entry(&rows, &posted.entry);
    let reversal = entry(&rows, &posted.reversal);
    assert_eq!(accrual.day, "2026-01-31");
    assert_eq!(reversal.day, "2026-02-01");
    assert_eq!(
        accrual.posting.as_deref(),
        Some(format!("accrual:{}", posted.id).as_str())
    );
    assert_eq!(
        accrual.document.as_deref(),
        Some(format!("accrual:{}", posted.id).as_str())
    );
    assert_eq!(accrual.lines.len(), 3);
    assert_eq!(accrual.lines[0].account, "181");
    assert_eq!(accrual.lines[0].debit, Decimal::from(20));
    assert_eq!(accrual.lines[1].account, "600");
    assert_eq!(accrual.lines[1].credit, Decimal::from(10));
    assert_eq!(accrual.lines[2].credit, Decimal::from(10));
    assert_reversal(accrual, reversal);
    assert_reversal(mirror(&rows, &accrual.id), mirror(&rows, &reversal.id));
    assert_eq!(mirror(&rows, &accrual.id).lines, accrual.lines);
    assert_eq!(count(&world.handle, "accrual_line").await?, 2);
    Ok(())
}

#[tokio::test]
async fn purchase_uses_stock_variation_and_accrued_liability_in_both_ledgers() -> Result<()> {
    let world = ready().await?;
    let preview = preview(Direction::Purchase);
    let posted = accrued::post(
        &world.ctx,
        &preview,
        preview.clone(),
        "2026-03-31",
        "purchase",
    )
    .await?;
    let rows = entries(&world.handle).await?;
    let accrual = entry(&rows, &posted.entry);
    assert_eq!(accrual.lines.len(), 3);
    assert_eq!(accrual.lines[0].account, "153");
    assert_eq!(accrual.lines[0].debit, Decimal::from(10));
    assert_eq!(accrual.lines[2].account, "381");
    assert_eq!(accrual.lines[2].credit, Decimal::from(20));
    assert_reversal(accrual, entry(&rows, &posted.reversal));
    assert_reversal(mirror(&rows, &accrual.id), mirror(&rows, &posted.reversal));
    Ok(())
}

#[tokio::test]
async fn retries_and_concurrent_posting_return_the_same_pair() -> Result<()> {
    let world = ready().await?;
    let preview = preview(Direction::Sale);
    let (first, second) = tokio::join!(
        accrued::post(
            &world.ctx,
            &preview,
            preview.clone(),
            "2026-01-31",
            "general"
        ),
        accrued::post(
            &world.ctx,
            &preview,
            preview.clone(),
            "2026-01-31",
            "general"
        )
    );
    let first = first?;
    let second = second?;
    assert_eq!(first, second);

    let mut now_invoiced = preview.clone();
    now_invoiced.orders.clear();
    now_invoiced.total_minor = 0;
    let retry = accrued::post(&world.ctx, &preview, now_invoiced, "2026-01-31", "general").await?;
    assert_eq!(retry, first);
    assert_eq!(count(&world.handle, "accrual").await?, 1);
    assert_eq!(count(&world.handle, "accrual_line").await?, 2);
    assert_eq!(count(&world.handle, "journal_entry").await?, 4);
    Ok(())
}

#[tokio::test]
async fn stale_sources_closed_periods_and_cross_company_batches_fail_closed() -> Result<()> {
    let world = ready().await?;
    let preview = preview(Direction::Sale);
    let mut changed = preview.clone();
    changed.orders[0].version += 1;
    let error = accrued::post(&world.ctx, &preview, changed, "2026-01-31", "general")
        .await
        .expect_err("stale source");
    assert_eq!(error.code, "accounting.accrual_preview_stale");

    let mut cross = preview.clone();
    let mut other = cross.orders[0].clone();
    other.id = "order2".into();
    other.company = "other".into();
    other.lines[0].id = "other1".into();
    other.lines[1].id = "other2".into();
    cross.orders.push(other);
    let error = accrued::post(&world.ctx, &cross, cross.clone(), "2026-01-31", "general")
        .await
        .expect_err("mixed companies");
    assert_eq!(error.code, "accounting.accrual_cross_company");

    world
        .handle
        .conn()
        .query("CREATE type::record('fiscal_period', '2026-02') SET state = 'closed';")
        .await?
        .check()?;
    let error = accrued::post(
        &world.ctx,
        &preview,
        preview.clone(),
        "2026-01-31",
        "general",
    )
    .await
    .expect_err("closed reversal period");
    assert_eq!(error.code, "accounting.period_closed");
    assert_eq!(count(&world.handle, "accrual").await?, 0);
    assert_eq!(count(&world.handle, "journal_entry").await?, 0);
    Ok(())
}

#[tokio::test]
async fn an_interrupted_accrual_resumes_without_a_second_base_posting() -> Result<()> {
    let world = ready().await?;
    let preview = preview(Direction::Sale);
    world
        .handle
        .conn()
        .query(
            "CREATE type::record('accrual', 'interrupted') SET day = '2026-01-31',
                 reversal_day = '2026-02-01', direction = 'sale', currency = 'TRY',
                 journal = 'general', orders = ['order1'], company = type::record('company', 'the'),
                 created_by = 'test';
             CREATE accrual_line SET accrual = type::record('accrual', 'interrupted'),
                 company = type::record('company', 'the'), line = 'line1', order = 'order1',
                 cutoff = '2026-01-31', direction = 'sale', source_version = 4,
                 quantity = 2dec, unit_price_minor = 500, amount_minor = 1000;
             CREATE type::record('journal_entry', 'interrupted_base') SET
                 number = 'YEV-2026-000090', day = '2026-01-31', period = '2026-01',
                 description = 'Accrued sale 2026-01-31', source = 'posting', journal = 'general',
                 ledger = 'VUK', company = type::record('company', 'the'),
                 posting = 'accrual:interrupted', document = 'accrual:interrupted',
                 lines = [{
                     account: (SELECT VALUE id FROM account WHERE code = '181')[0],
                     debit: 10dec, credit: 0dec, note: NONE,
                     analytic: [{account: 'cost-centre', kurus: 1000}]
                 }, {
                     account: (SELECT VALUE id FROM account WHERE code = '600')[0],
                     debit: 0dec, credit: 10dec, note: NONE
                 }], created_by = 'test';
             CREATE type::record('journal_entry', 'interrupted_mirror') SET
                 number = 'YEV-2026-000090', day = '2026-01-31', period = '2026-01',
                 description = 'Accrued sale 2026-01-31', source = 'posting', journal = 'general',
                 ledger = 'TFRS_IFRS', base = type::record('journal_entry', 'interrupted_base'),
                 company = type::record('company', 'the'), posting = 'accrual:interrupted',
                 document = 'accrual:interrupted',
                 lines = (SELECT VALUE lines FROM type::record('journal_entry', 'interrupted_base'))[0],
                 created_by = 'test';
             UPDATE type::record('accrual', 'interrupted')
                 SET entry = type::record('journal_entry', 'interrupted_base');
             CREATE type::record('fiscal_period', '2026-02') SET state = 'closed';",
        )
        .await?
        .check()?;

    let error = accrued::post(
        &world.ctx,
        &preview,
        preview.clone(),
        "2026-01-31",
        "general",
    )
    .await
    .expect_err("the reversal cannot enter a closed period");
    assert_eq!(error.code, "accounting.period_closed");
    assert_eq!(count(&world.handle, "journal_entry").await?, 2);

    world
        .handle
        .conn()
        .query(
            "UPDATE type::record('fiscal_period', '2026-02') SET state = 'open',
                 reopen_reason = 'Finish the interrupted accrual', version = version + 1;",
        )
        .await?
        .check()?;
    let posted = accrued::post(
        &world.ctx,
        &preview,
        preview.clone(),
        "2026-01-31",
        "general",
    )
    .await?;
    assert_eq!(posted.id, "interrupted");
    assert_eq!(posted.entry, "interrupted_base");
    assert_eq!(count(&world.handle, "journal_entry").await?, 4);
    let rows = entries(&world.handle).await?;
    let base = entry(&rows, "interrupted_base");
    let reversal = entry(&rows, &posted.reversal);
    assert_reversal(base, reversal);
    assert_eq!(reversal.lines[0].analytic, base.lines[0].analytic);
    Ok(())
}
