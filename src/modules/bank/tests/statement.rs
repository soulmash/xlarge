//! Statement files and reconciliation rules (spec 178).

use rust_decimal::Decimal;
use serde_json::json;
use xlarge_module_bank::model::{NewAccount, NewLine, NewRule, RuleChange};
use xlarge_module_bank::{banking, reconcile, statement};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

struct World {
    ctx: Ctx,
    handle: Handle,
    partner: String,
}

fn d(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a number")
}

async fn ready() -> Result<World> {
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
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_currency::migrate(&handle).await?;
    xlarge_module_currency::actions::seed(&handle).await?;
    xlarge_module_accounting::migrate(&handle).await?;
    xlarge_module_accounting::ledger::seed(&handle).await?;
    xlarge_module_bank::migrate(&handle).await?;
    identity::create_user(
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
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    let partner = xlarge_module_partners::actions::create(
        &handle,
        serde_json::from_value(json!({ "name": "Kiracı A.Ş.", "kind": "supplier" }))
            .expect("a partner"),
    )
    .await?
    .id;
    xlarge_module_bank::banking::add_account(
        &ctx,
        NewAccount {
            name: "Main".into(),
            bank: "Ziraat".into(),
            iban: "TR330006100519786457841326".into(),
            currency: None,
            ledger_account: "102".into(),
        },
    )
    .await?;
    Ok(World {
        ctx,
        handle,
        partner,
    })
}

const CSV: &str = "\
day,amount,description,balance,id
2026-11-01,10.005,KİRA ÖDEMESİ,100.00,R1
2026-11-02,-12.00,MASRAF,,
";

#[tokio::test]
async fn a_file_loads_lines_rounds_half_up_and_a_second_load_adds_nothing() -> Result<()> {
    let world = ready().await?;
    let first = statement::import(&world.ctx, "TR330006100519786457841326", "csv", CSV).await?;
    assert_eq!(first.added, 2);
    assert_eq!(first.skipped, 0);
    assert_eq!(first.lines[0].amount, d("10.01"));
    assert_eq!(first.lines[0].direction, "in");
    assert_eq!(first.lines[0].description, "KİRA ÖDEMESİ");
    assert_eq!(first.lines[1].direction, "out");
    assert_eq!(first.lines[1].amount, d("12.00"));

    let again = statement::import(&world.ctx, "Main", "csv", CSV).await?;
    assert_eq!(again.added, 0);
    assert_eq!(again.skipped, 2);

    let wrong = statement::import(
        &world.ctx,
        "Main",
        "camt.053",
        r#"<Document><BkToCstmrStmt><Stmt>
            <Acct><Id><IBAN>DE89370400440532013000</IBAN></Id></Acct>
            <Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd>
            <BookgDt><Dt>2026-11-03</Dt></BookgDt></Ntry>
            </Stmt></BkToCstmrStmt></Document>"#,
    )
    .await;
    assert_eq!(
        wrong.expect_err("another account").code,
        "bank.statement_account"
    );
    Ok(())
}

#[tokio::test]
async fn a_typed_line_and_the_same_file_line_share_one_identity() -> Result<()> {
    let world = ready().await?;
    banking::add_line(
        &world.ctx,
        NewLine {
            account: "Main".into(),
            bank_id: None,
            day: "2026-11-01".into(),
            amount: d("10.005"),
            direction: None,
            description: Some("KİRA ÖDEMESİ".into()),
            counterparty: None,
            balance: Some(d("100")),
        },
    )
    .await?;
    let loaded = statement::import(
        &world.ctx,
        "Main",
        "csv",
        "day,amount,description,balance,id\n2026-11-01,10.005,KİRA ÖDEMESİ,100.00,\n",
    )
    .await?;
    assert_eq!(loaded.added, 0);
    assert_eq!(loaded.skipped, 1);
    Ok(())
}

#[tokio::test]
async fn a_rule_proposes_the_account_and_the_partner_and_a_person_confirms() -> Result<()> {
    let world = ready().await?;
    let loaded = statement::import(&world.ctx, "Main", "csv", CSV).await?;
    let rent = &loaded.lines[0];
    let fee = &loaded.lines[1];

    let broad = reconcile::add(
        &world.ctx,
        NewRule {
            name: "Rent".into(),
            text: Some("kira".into()),
            amount: None,
            direction: Some("in".into()),
            account: "770".into(),
            partner: Some(world.partner.clone()),
        },
    )
    .await?;
    let exact = reconcile::add(
        &world.ctx,
        NewRule {
            name: "Rent exact".into(),
            text: Some("kira".into()),
            amount: Some(d("10.01")),
            direction: None,
            account: "770".into(),
            partner: Some(world.partner.clone()),
        },
    )
    .await?;
    let bare = reconcile::add(
        &world.ctx,
        NewRule {
            name: "Anything".into(),
            text: None,
            amount: None,
            direction: None,
            account: "770".into(),
            partner: None,
        },
    )
    .await;
    assert_eq!(
        bare.expect_err("a rule with no mark").code,
        "bank.rule_needs_a_mark"
    );

    let proposed = reconcile::proposals(&world.ctx, &rent.id).await?;
    assert_eq!(proposed[0].rule, exact.id);
    assert_eq!(proposed[0].account, "770");
    assert_eq!(proposed[0].partner.as_deref(), Some(world.partner.as_str()));
    assert!(proposed.iter().any(|row| row.rule == broad.id));
    assert!(reconcile::proposals(&world.ctx, &fee.id).await?.is_empty());

    let confirmed = reconcile::confirm(
        &world.ctx,
        &format!("{}#{}", rent.id, exact.id),
        rent.version,
    )
    .await?;
    assert_eq!(confirmed.account, "770");
    assert_eq!(confirmed.partner.as_deref(), Some(world.partner.as_str()));
    assert_eq!(
        xlarge_module_bank::banking::line(&world.handle, &rent.id)
            .await?
            .state,
        "open"
    );
    let again = reconcile::confirm(
        &world.ctx,
        &format!("{}#{}", rent.id, exact.id),
        rent.version,
    )
    .await?;
    assert_eq!(again.id, confirmed.id);
    let other = reconcile::confirm(
        &world.ctx,
        &format!("{}#{}", rent.id, broad.id),
        rent.version,
    )
    .await;
    assert_eq!(
        other.expect_err("one confirmation").code,
        "bank.rule_already_confirmed"
    );

    // Two confirms that both passed the read meet on the line's one row.
    let loaded = statement::import(
        &world.ctx,
        "Main",
        "csv",
        "day,amount,description,balance,id\n2026-11-04,10.005,KİRA,40.00,R2\n",
    )
    .await?;
    let line = &loaded.lines[0];
    reconcile::overlap_for_test(true);
    let exact_proposal = format!("{}#{}", line.id, exact.id);
    let broad_proposal = format!("{}#{}", line.id, broad.id);
    let (one, two) = tokio::join!(
        reconcile::confirm(&world.ctx, &exact_proposal, line.version),
        reconcile::confirm(&world.ctx, &broad_proposal, line.version),
    );
    reconcile::overlap_for_test(false);
    let mut outcomes = [one, two];
    outcomes.sort_by_key(|outcome| outcome.is_err());
    assert!(outcomes[0].is_ok(), "{outcomes:?}");
    let err = outcomes[1].as_ref().unwrap_err();
    assert_eq!(err.code, "bank.rule_already_confirmed");

    reconcile::update(
        &world.ctx,
        RuleChange {
            id: broad.id.clone(),
            version: broad.version,
            name: broad.name.clone(),
            text: broad.text.clone(),
            amount: broad.amount,
            direction: broad.direction.clone(),
            account: broad.account.clone(),
            partner: broad.partner.clone(),
            archived: true,
        },
    )
    .await?;
    assert!(
        reconcile::list(&world.handle)
            .await?
            .iter()
            .all(|rule| rule.id != broad.id)
    );
    Ok(())
}
