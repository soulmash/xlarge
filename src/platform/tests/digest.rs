//! The figures mail (spec 178): off until a person turns it on, then the
//! numbers they may see in this workspace, on the days they asked, once.

use std::sync::{Arc, Mutex};

use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::digest::{self, Asked, Figures, FiguresOf};
use xlarge_platform::entitlement;
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::jobs::{self};
use xlarge_platform::mail::{Answer, Letter};
use xlarge_platform::outgoing::{self, Limits, Post};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

const PASSWORD: &str = "a long enough password";

struct Seen {
    tenant: String,
    since: String,
    sales: bool,
    collections: bool,
    open_invoices: bool,
    stock_alerts: bool,
    /// The figures call's company scope. The machine is open; the person is not.
    restricted: bool,
    companies: Vec<String>,
    /// The mail is counted as the person. An open scope is the machine,
    /// which sees every company (spec 189).
    narrowed: bool,
}

static ASKED: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

struct Fake;

impl FiguresOf for Fake {
    fn figures<'a>(
        &'a self,
        ctx: &'a Ctx,
        since: &'a str,
        asked: Asked,
    ) -> futures::future::BoxFuture<'a, Result<Figures>> {
        Box::pin(async move {
            let scope = ctx.handle().company_scope();
            ASKED.lock().expect("asked").push(Seen {
                tenant: ctx.tenant().as_str().to_string(),
                since: since.to_string(),
                sales: asked.sales,
                collections: asked.collections,
                open_invoices: asked.open_invoices,
                stock_alerts: asked.stock_alerts,
                restricted: scope.restricted,
                companies: scope.companies,
                narrowed: !ctx.sees_every_company(),
            });
            let (sales, collections, open_invoices, stock_alerts) =
                if ctx.tenant().as_str() == "globex" {
                    (9, 8, 7, 2)
                } else {
                    (3, 4, 5, 6)
                };
            Ok(Figures {
                sales: asked.sales.then_some(sales),
                collections: asked.collections.then_some(collections),
                open_invoices: asked.open_invoices.then_some(open_invoices),
                stock_alerts: asked.stock_alerts.then_some(stock_alerts),
            })
        })
    }
}

static FAKE: Fake = Fake;

fn registry() -> Registry {
    let mut registry = Registry::new();
    registry
        .add(xlarge_platform::actions::definitions())
        .expect("the platform's own actions");
    registry
}

async fn workspace(db: &Db, key: &str, name: &str) -> Result<()> {
    tenant::create(
        db,
        NewTenant {
            key: key.into(),
            name: name.into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    for module in ["sales", "invoice", "stock"] {
        entitlement::grant(db, key, module, None, None).await?;
    }
    Ok(())
}

async fn sign_in(db: &Db, tenant: &str, email: &str) -> Result<Ctx> {
    let handle = db.tenant(&TenantId::parse(tenant)?).await?;
    let grant = identity::sign_in(&handle, email, PASSWORD).await?;
    Ctx::open(db, &Store::in_memory(), tenant, &grant.token).await
}

async fn add_person(db: &Db, tenant: &str, email: &str, role: Role) -> Result<()> {
    let handle = db.tenant(&TenantId::parse(tenant)?).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    Ok(())
}

async fn narrow_to_sales(db: &Db, tenant: &str, email: &str) -> Result<()> {
    let handle = db.tenant(&TenantId::parse(tenant)?).await?;
    handle
        .conn()
        .query("UPDATE app_user SET modules = ['sales'] WHERE email = $email")
        .bind(("email", email.to_string()))
        .await?
        .check()?;
    Ok(())
}

async fn choose(ctx: &Ctx, registry: &Registry, digest: &str) -> Result<()> {
    registry
        .call(
            ctx,
            "auth.set_digest",
            serde_json::json!({ "digest": digest }),
        )
        .await?;
    Ok(())
}

async fn force_job(ctx: &Ctx) -> Result<()> {
    ctx.handle()
        .conn()
        .query("UPDATE job SET next_run_at = time::now() - 1s WHERE key = 'auth.send_digest'")
        .await?
        .check()?;
    Ok(())
}

async fn take_mail(ctx: &Ctx, seen: &Arc<Mutex<Vec<Letter>>>) -> Result<()> {
    ctx.handle()
        .conn()
        .query("UPDATE mail SET next_at = time::now() - 1s, version += 1 WHERE state = 'waiting'")
        .await?
        .check()?;
    let kept = seen.clone();
    let post = Post::stand_in(move |letter| {
        kept.lock().expect("letters").push(letter.clone());
        Answer::Taken
    });
    outgoing::drain(ctx, &post, Limits::default()).await?;
    Ok(())
}

async fn run_day(
    acme: &Ctx,
    globex: &Ctx,
    registry: &Registry,
    seen: &Arc<Mutex<Vec<Letter>>>,
) -> Result<()> {
    force_job(acme).await?;
    force_job(globex).await?;
    let acme_pass = jobs::tick(acme, registry, "UTC", "runner").await?;
    assert_eq!(acme_pass.failed, 0, "acme: {acme_pass:?}");
    assert_eq!(acme_pass.ran, 1, "acme: {acme_pass:?}");
    let globex_pass = jobs::tick(globex, registry, "UTC", "runner").await?;
    assert_eq!(globex_pass.failed, 0, "globex: {globex_pass:?}");
    assert_eq!(globex_pass.ran, 1, "globex: {globex_pass:?}");
    take_mail(acme, seen).await?;
    take_mail(globex, seen).await?;
    Ok(())
}

fn for_address<'a>(seen: &'a [Letter], address: &str) -> Vec<&'a Letter> {
    seen.iter().filter(|letter| letter.to == address).collect()
}

#[tokio::test]
async fn a_person_gets_the_figures_they_may_see_on_the_days_they_asked() -> Result<()> {
    digest::wire(&FAKE);
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("a clock"));
    workspace(&db, "acme", "Acme").await?;
    workspace(&db, "globex", "Globex").await?;

    add_person(&db, "acme", "owner@acme.example", Role::Owner).await?;
    add_person(&db, "acme", "ada@acme.example", Role::Staff).await?;
    add_person(&db, "acme", "ben@acme.example", Role::Staff).await?;
    add_person(&db, "globex", "owner@globex.example", Role::Owner).await?;
    add_person(&db, "globex", "gia@globex.example", Role::Staff).await?;
    narrow_to_sales(&db, "acme", "ada@acme.example").await?;

    let registry = registry();
    let owner = sign_in(&db, "acme", "owner@acme.example").await?;
    let off = registry
        .call(&owner, "auth.digest", serde_json::json!({}))
        .await?;
    assert_eq!(off["digest"], "off");

    let ada = sign_in(&db, "acme", "ada@acme.example").await?;
    let refused = registry
        .call(
            &ada,
            "auth.set_digest",
            serde_json::json!({ "digest": "hourly" }),
        )
        .await
        .expect_err("hourly is not a choice");
    assert_eq!(refused.code, "auth.digest.unknown");
    choose(&ada, &registry, "daily").await?;
    let daily = registry
        .call(&ada, "auth.digest", serde_json::json!({}))
        .await?;
    assert_eq!(daily["digest"], "daily");

    let ben = sign_in(&db, "acme", "ben@acme.example").await?;
    choose(&ben, &registry, "weekly").await?;
    let gia = sign_in(&db, "globex", "gia@globex.example").await?;
    choose(&gia, &registry, "daily").await?;

    let acme = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    let globex = Ctx::system(&db, &Store::in_memory(), "globex").await?;
    let seen = Arc::new(Mutex::new(Vec::new()));
    run_day(&acme, &globex, &registry, &seen).await?;

    let letters = seen.lock().expect("letters").clone();
    assert!(for_address(&letters, "owner@acme.example").is_empty());
    assert!(for_address(&letters, "owner@globex.example").is_empty());
    let ada_mail = for_address(&letters, "ada@acme.example");
    assert_eq!(ada_mail.len(), 1);
    assert!(ada_mail[0].subject.contains("Figures for 2026-10-14"));
    assert!(ada_mail[0].body.contains("Sales orders: 3"));
    assert!(ada_mail[0].body.contains("Satış siparişleri: 3"));
    assert!(!ada_mail[0].body.contains("Collections"));
    assert!(!ada_mail[0].body.contains("Sales orders: 9"));
    let ben_mail = for_address(&letters, "ben@acme.example");
    assert_eq!(ben_mail.len(), 1);
    assert!(ben_mail[0].body.contains("Sales orders: 3"));
    assert!(ben_mail[0].body.contains("Collections: 4"));
    assert!(ben_mail[0].body.contains("Open invoices: 5"));
    assert!(ben_mail[0].body.contains("Stock alerts: 6"));
    assert!(!ben_mail[0].body.contains("Sales orders: 9"));
    let gia_mail = for_address(&letters, "gia@globex.example");
    assert_eq!(gia_mail.len(), 1);
    assert!(gia_mail[0].body.contains("Sales orders: 9"));
    assert!(gia_mail[0].body.contains("Collections: 8"));

    {
        let asked = ASKED.lock().expect("asked");
        assert!(asked.iter().any(|one| {
            one.tenant == "acme"
                && one.since == "2026-10-14"
                && one.sales
                && !one.collections
                && !one.open_invoices
                && !one.stock_alerts
        }));
        assert!(asked.iter().any(|one| {
            one.tenant == "acme"
                && one.since == "2026-10-07"
                && one.sales
                && one.collections
                && one.open_invoices
                && one.stock_alerts
        }));
        assert!(asked.iter().any(|one| {
            one.tenant == "globex"
                && one.since == "2026-10-14"
                && one.sales
                && one.collections
                && one.open_invoices
                && one.stock_alerts
        }));
        assert!(
            asked.iter().all(|one| one.narrowed),
            "the figures are counted as the person, not the machine"
        );
    }

    // The same day sends nothing again.
    run_day(&acme, &globex, &registry, &seen).await?;
    assert_eq!(seen.lock().expect("letters").len(), 3);

    db.set_clock(Clock::fixed("2026-10-15T09:00:00Z").expect("a clock"));
    run_day(&acme, &globex, &registry, &seen).await?;
    let letters = seen.lock().expect("letters").clone();
    assert_eq!(for_address(&letters, "ada@acme.example").len(), 2);
    assert_eq!(for_address(&letters, "ben@acme.example").len(), 1);
    assert_eq!(for_address(&letters, "gia@globex.example").len(), 2);

    db.set_clock(Clock::fixed("2026-10-21T09:00:00Z").expect("a clock"));
    run_day(&acme, &globex, &registry, &seen).await?;
    let letters = seen.lock().expect("letters").clone();
    assert_eq!(for_address(&letters, "ada@acme.example").len(), 3);
    assert_eq!(for_address(&letters, "ben@acme.example").len(), 2);
    assert_eq!(for_address(&letters, "gia@globex.example").len(), 3);
    assert_eq!(for_address(&letters, "owner@acme.example").len(), 0);
    let ben_again = for_address(&letters, "ben@acme.example");
    assert!(
        ben_again
            .iter()
            .any(|letter| letter.subject.contains("2026-10-21"))
    );
    assert!(
        ben_again
            .iter()
            .all(|letter| letter.body.contains("Sales orders: 3"))
    );
    Ok(())
}

/// The night job is the machine. The figures it mails are still that
/// person's companies, not every company in the workspace (spec 189).
#[tokio::test]
async fn the_figures_mail_is_counted_as_the_person_it_is_for() -> Result<()> {
    digest::wire(&FAKE);
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("a clock"));
    workspace(&db, "acme", "Acme").await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    handle
        .conn()
        .query("CREATE company:subsidiary SET name = 'Subsidiary'")
        .await?
        .check()?;
    let side = identity::create_user(
        &handle,
        NewUser {
            email: "side@acme.example".into(),
            name: "Side".into(),
            role: Role::Staff,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    identity::add_company_member(&handle, "subsidiary", &side.id).await?;
    let registry = registry();
    let signed = sign_in(&db, "acme", "side@acme.example").await?;
    choose(&signed, &registry, "daily").await?;
    let machine = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    force_job(&machine).await?;
    let pass = jobs::tick(&machine, &registry, "UTC", "runner").await?;
    assert_eq!(pass.failed, 0, "{pass:?}");
    assert_eq!(pass.ran, 1, "{pass:?}");
    let asked = ASKED.lock().expect("asked");
    let mine = asked
        .iter()
        .find(|one| one.tenant == "acme" && one.companies == ["subsidiary"])
        .expect("the mail asked for this person's figures");
    assert!(mine.restricted, "the machine's open scope counted the mail");
    assert_eq!(mine.companies, vec!["subsidiary".to_string()]);
    Ok(())
}
