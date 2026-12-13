//! Spec 189. An alert rule belongs to the person who wrote it, or to the
//! workspace when nobody did. The alert reader's record carries that owner's
//! companies, and the database rule is what leaves the other company's
//! invoices out.

use xlarge_platform::company;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Credentials, Db, Handle, Level, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::notify::{self, Level as NoticeLevel, NewRule};
use xlarge_platform::tenant::{self, NewTenant};

fn root() -> Credentials {
    Credentials {
        username: "root".into(),
        password: "a long server password".into(),
        level: Level::Root,
    }
}

fn counting() -> NewRule {
    NewRule {
        key: "ada.foreign_invoices".into(),
        name: "Invoices".into(),
        query: "SELECT record::id(id) AS id FROM invoice".into(),
        code: "ada.foreign_invoices".into(),
        level: Some(NoticeLevel::Warning),
        role: Some(Role::Manager),
        link: None,
    }
}

async fn add_company(handle: &Handle, id: &str) -> Result<()> {
    handle
        .conn()
        .query(
            "CREATE type::record('company', $id) SET
                 name = $id, tax_number = '1234567890', tax_office = 'Kadikoy',
                 address = 'Istanbul'",
        )
        .bind(("id", id.to_string()))
        .await?
        .check()?;
    Ok(())
}

/// A database that signs in, so the alert session is the reader and not the
/// editor. An in-memory database with no credentials runs the sweep as the
/// server, and the server bypasses the company rule.
async fn signed() -> Result<(Db, Ctx)> {
    let db = Db::connect_as("mem://", "yerly", Some(root())).await?;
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
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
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
    add_company(&handle, "north").await?;
    add_company(&handle, "south").await?;
    handle
        .conn()
        .query(format!(
            "DEFINE TABLE invoice SCHEMALESS {rule};
             CREATE invoice:north SET company = type::record('company', 'north');
             CREATE invoice:south SET company = type::record('company', 'south');",
            rule = company::RULE
        ))
        .await?
        .check()?;
    let ctx = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    Ok((db, ctx))
}

async fn abouts(handle: &Handle) -> Result<Vec<String>> {
    let owner = identity::get_user(handle, "owner@example.com").await?;
    let waiting = notify::unread(handle, &owner.id, Role::Owner).await?;
    let mut ids: Vec<String> = waiting
        .into_iter()
        .filter_map(|notice| notice.about)
        .collect();
    ids.sort();
    Ok(ids)
}

#[tokio::test]
async fn a_person_in_one_company_counts_none_of_anothers_invoices() -> Result<()> {
    let (_db, ctx) = signed().await?;
    let ada = identity::create_user(
        ctx.handle(),
        NewUser {
            email: "ada@north.example".into(),
            name: "Ada".into(),
            role: Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    identity::add_company_member(ctx.handle(), "north", &ada.id).await?;
    let written = notify::put_owned_rule(ctx.handle(), counting(), &ada.id).await?;
    assert_eq!(written.author.as_deref(), Some(ada.id.as_str()));

    let found = notify::evaluate(&ctx).await?;
    assert_eq!(found.broken, 0, "the rule ran");
    assert_eq!(found.rules, 1);
    assert_eq!(
        found.raised, 1,
        "north's invoice is counted and south's is not"
    );
    assert_eq!(abouts(ctx.handle()).await?, vec!["north".to_string()]);
    Ok(())
}

#[tokio::test]
async fn a_workspace_rule_counts_every_companys_invoices() -> Result<()> {
    let (_db, ctx) = signed().await?;
    let written = notify::put_rule(ctx.handle(), counting()).await?;
    assert_eq!(written.author, None);

    let found = notify::evaluate(&ctx).await?;
    assert_eq!(found.broken, 0, "the sweep ran");
    assert_eq!(found.raised, 2, "a workspace rule sees both companies");
    assert_eq!(
        abouts(ctx.handle()).await?,
        vec!["north".to_string(), "south".to_string()]
    );
    Ok(())
}

#[test]
fn a_workspace_rule_is_the_owners_or_a_managers() {
    assert!(notify::workspace_rule_allowed(Role::Owner));
    assert!(notify::workspace_rule_allowed(Role::Manager));
    assert!(!notify::workspace_rule_allowed(Role::Operator));
    assert!(!notify::workspace_rule_allowed(Role::Accountant));
    assert!(!notify::workspace_rule_allowed(Role::Staff));
}

#[tokio::test]
async fn a_rule_from_before_its_author_is_kept() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    notify::put_rule(&handle, counting()).await?;
    handle
        .conn()
        .query(format!(
            "REMOVE FIELD author ON alert_rule;
             UPDATE type::record('{table}', 'identity') SET version = $before, fingerprint = NONE;",
            table = xlarge_platform::schema::VERSION_TABLE
        ))
        .bind(("before", identity::SCHEMA_VERSION - 1))
        .await?
        .check()?;
    identity::migrate(&handle).await?;
    let rules = notify::rules(&handle).await?;
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].key, "ada.foreign_invoices");
    assert_eq!(
        rules[0].author, None,
        "an older rule stays a workspace rule"
    );
    Ok(())
}
