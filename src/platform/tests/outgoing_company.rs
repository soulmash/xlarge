//! The outbox stays inside the company wall.
//!
//! A mail belongs to the company of the record it is about, when that record
//! is company-tagged, and otherwise to the company its sender was working in.
//! A manager narrowed to one company neither lists, opens, corrects, sends
//! nor sends again another company's mail: its words carry links that open
//! without signing in, and a draft's files would go to whatever address it was
//! corrected to.

use serde_json::{Value, json};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::outgoing::{self, Outgoing};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

struct World {
    db: Db,
    handle: Handle,
    store: Store,
    registry: Registry,
}

/// Two companies: `the`, the workspace's first, and `north`, each with an
/// invoice a mail can be about.
async fn two_companies() -> Result<World> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db
        .tenant(&xlarge_platform::db::TenantId::parse("acme")?)
        .await?;
    identity::migrate(&handle).await?;
    handle
        .conn()
        .query(
            "CREATE type::record('company', 'north') SET
                 name = 'North', tax_number = '1234567890',
                 tax_office = 'Kadikoy', address = 'Istanbul';
             CREATE type::record('invoice', 'a1') SET company = type::record('company', 'the');
             CREATE type::record('invoice', 'b1') SET company = type::record('company', 'north');",
        )
        .await?
        .check()?;
    let mut registry = Registry::new();
    registry.add(outgoing::definitions())?;
    Ok(World {
        db,
        handle,
        store: Store::in_memory(),
        registry,
    })
}

/// A person in `companies`, signed in: the context the door opens for them.
async fn member(world: &World, email: &str, role: Role, companies: &[&str]) -> Result<Ctx> {
    let user = identity::create_user(
        &world.handle,
        NewUser {
            email: email.into(),
            name: "Someone".into(),
            role,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    for company in companies {
        identity::add_company_member(&world.handle, company, &user.id).await?;
    }
    let grant = identity::sign_in(&world.handle, email, "a long enough password").await?;
    Ctx::open(&world.db, &world.store, "acme", &grant.token).await
}

fn a_mail(about: &str, subject: &str, draft: bool) -> Outgoing {
    Outgoing {
        kind: "invoice.sent".into(),
        about: about.into(),
        address: "buyer@customer.example".into(),
        subject: subject.into(),
        body: "Your invoice: https://acme.example/api/v1/shared/a-bearer-secret".into(),
        files: Vec::new(),
        draft,
        for_whom: None,
    }
}

fn titles(listing: &Value) -> Vec<String> {
    let mut titles: Vec<String> = listing["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|row| row["title"].as_str().expect("a title").to_string())
        .collect();
    titles.sort();
    titles
}

#[tokio::test]
async fn a_manager_of_one_company_reads_and_changes_only_that_companys_mail() -> Result<()> {
    let world = two_companies().await?;
    let machine = Ctx::system(&world.db, &world.store, "acme").await?;
    let mia = member(&world, "mia@example.com", Role::Manager, &["the"]).await?;
    let nora = member(&world, "nora@example.com", Role::Manager, &["north"]).await?;

    // About a tagged record: the record's company, whoever queued it.
    let ours = outgoing::queue(&machine, a_mail("invoice:a1", "Ours", false))
        .await?
        .expect("queued");
    let theirs = outgoing::queue(&machine, a_mail("invoice:b1", "Theirs", false))
        .await?
        .expect("queued");
    // About nothing tagged: the company its sender was working in.
    let draft = outgoing::queue(&nora, a_mail("sample:n1", "Their draft", true))
        .await?
        .expect("queued");
    world
        .handle
        .conn()
        .query("UPDATE type::record('mail', $id) SET state = 'given_up', version += 1")
        .bind(("id", theirs.id.clone()))
        .await?
        .check()?;
    let theirs = outgoing::get(&world.handle, &theirs.id).await?;

    let listed = world.registry.call(&mia, "mail.list", json!({})).await?;
    assert_eq!(titles(&listed), vec!["Ours".to_string()]);
    let opened = world
        .registry
        .call(&mia, "mail.one", json!({ "id": theirs.id }))
        .await
        .expect_err("another company's mail");
    assert_eq!(opened.code, "mail.not_found");
    let again = world
        .registry
        .call(
            &mia,
            "mail.again",
            json!({ "id": theirs.id, "version": theirs.version }),
        )
        .await
        .expect_err("another company's mail is not sent again");
    assert_eq!(again.code, "mail.not_found");
    let corrected = world
        .registry
        .call(
            &mia,
            "mail.correct",
            json!({ "id": draft.id, "version": draft.version, "address": "mia@elsewhere.example" }),
        )
        .await
        .expect_err("another company's draft is not corrected");
    assert_eq!(corrected.code, "mail.not_found");
    let sent = world
        .registry
        .call(
            &mia,
            "mail.send_draft",
            json!({ "id": draft.id, "version": draft.version }),
        )
        .await
        .expect_err("another company's draft is not sent");
    assert_eq!(sent.code, "mail.not_found");
    let kept = outgoing::get(&world.handle, &draft.id).await?;
    assert_eq!(kept.state, "draft");
    assert_eq!(kept.address.as_deref(), Some("buyer@customer.example"));
    assert_eq!(
        outgoing::get(&world.handle, &theirs.id).await?.state,
        "given_up"
    );

    // Their own company's mail still opens; the other manager sees theirs.
    let shown = world
        .registry
        .call(&mia, "mail.one", json!({ "id": ours.id }))
        .await?;
    assert_eq!(shown["title"], "Ours");
    let north = world.registry.call(&nora, "mail.list", json!({})).await?;
    assert_eq!(
        titles(&north),
        vec!["Their draft".to_string(), "Theirs".to_string()]
    );
    world
        .registry
        .call(
            &nora,
            "mail.send_draft",
            json!({ "id": draft.id, "version": draft.version }),
        )
        .await?;

    // The machine is open and still sees every company's mail.
    let all = world
        .registry
        .call(&machine, "mail.list", json!({}))
        .await?;
    assert_eq!(titles(&all).len(), 3);
    Ok(())
}

#[tokio::test]
async fn a_mail_written_before_the_wall_is_the_first_companys() -> Result<()> {
    let world = two_companies().await?;
    let mia = member(&world, "mia@example.com", Role::Manager, &["the"]).await?;
    let nora = member(&world, "nora@example.com", Role::Manager, &["north"]).await?;
    // A row from before mail carried a company: no company stored.
    world
        .handle
        .conn()
        .query(
            "CREATE type::record('mail', 'old') SET kind = 'invoice.sent', about = 'invoice:b1',
                 address = 'buyer@customer.example', once = string::repeat('a', 64),
                 subject = 'Old', body = '', state = 'sent', company = NONE",
        )
        .await?
        .check()?;
    let ours = world.registry.call(&mia, "mail.list", json!({})).await?;
    assert_eq!(titles(&ours), vec!["Old".to_string()]);
    let theirs = world.registry.call(&nora, "mail.list", json!({})).await?;
    assert_eq!(titles(&theirs), Vec::<String>::new());
    Ok(())
}
