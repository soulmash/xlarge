//! Every company has the partner that is that company (spec 189). The one
//! the workspace starts with receives it when the books are brought up to
//! date. A company already stored receives it the same way. A company added
//! through the door receives it with the company, once the host has wired
//! the writer.

use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

async fn migrated() -> Result<xlarge_platform::db::Handle> {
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
    xlarge_module_uom::migrate(&handle).await?;
    xlarge_module_tax::migrate(&handle).await?;
    xlarge_module_currency::migrate(&handle).await?;
    xlarge_module_products::migrate(&handle).await?;
    xlarge_module_sales::migrate(&handle).await?;
    xlarge_module_invoice::migrate(&handle).await?;
    Ok(handle)
}

async fn partner_kind(handle: &xlarge_platform::db::Handle, id: &str) -> Result<Option<String>> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE kind FROM ONLY type::record('partner', $id)")
        .bind(("id", id.to_string()))
        .await?;
    response.take(0).map_err(Into::into)
}

#[tokio::test]
async fn a_company_receives_its_partner_and_keeps_it() -> Result<()> {
    let handle = migrated().await?;
    let first = identity::company_of(&handle, "the").await?.partner;
    let first = first.expect("company:the has a partner");
    assert_eq!(
        partner_kind(&handle, &first).await?.as_deref(),
        Some("both")
    );

    xlarge_module_invoice::company_partner::ensure_all(&handle).await?;
    let again = identity::company_of(&handle, "the").await?.partner;
    assert_eq!(again.as_deref(), Some(first.as_str()));

    handle
        .conn()
        .query("CREATE type::record('company', 'south') SET name = 'South'")
        .await?
        .check()?;
    xlarge_module_invoice::company_partner::ensure_all(&handle).await?;
    let south = identity::company_of(&handle, "south")
        .await?
        .partner
        .expect("an existing company receives a partner");
    assert_ne!(south, first);
    assert_eq!(
        partner_kind(&handle, &south).await?.as_deref(),
        Some("both")
    );

    xlarge_platform::company_partner::wire(&xlarge_module_invoice::company_partner::MAKER);
    let owner = identity::create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let east = identity::add_company(
        &handle,
        None,
        &owner.id,
        &["the".to_string()],
        None,
        "east",
        "East",
    )
    .await?;
    let partner = east.partner.expect("the new company brings its partner");
    assert_ne!(partner, first);
    assert_ne!(partner, south);
    assert_eq!(
        partner_kind(&handle, &partner).await?.as_deref(),
        Some("both")
    );
    Ok(())
}
