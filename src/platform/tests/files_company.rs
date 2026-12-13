//! An attachment stays inside the company wall (spec 189; the security review
//! of 2026-11-27, finding 2).
//!
//! A file belongs to the company of the record it is about, when that record
//! is company-tagged, and otherwise to the company of whoever attached it. A
//! person narrowed to one company neither lists, reads, downloads nor removes
//! another company's file, and the list does not name a file whose module
//! permission the reader lacks. A portal session reaches no file action.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::{self, NewAttachment, Retention, Store};
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

struct World {
    db: Db,
    handle: Handle,
    tenant: TenantId,
    store: Store,
    registry: Registry,
}

/// Two companies: `the`, the workspace's first, and `north`. Two records a
/// file can be about: `invoice:a1` of `the` and `invoice:b1` of `north`.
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
    let tenant = TenantId::parse("acme")?;
    let handle = db.tenant(&tenant).await?;
    identity::migrate(&handle).await?;
    handle
        .conn()
        .query(
            "CREATE type::record('company', 'north') SET
                 name = 'North', tax_number = '1234567890',
                 tax_office = 'Kadikoy', address = 'Istanbul';
             CREATE type::record('invoice', 'a1') SET company = type::record('company', 'the');
             CREATE type::record('invoice', 'b1') SET company = type::record('company', 'north');
             CREATE type::record('crm_lead', 'c1') SET company_ref = type::record('company', 'north');",
        )
        .await?
        .check()?;
    let mut registry = Registry::new();
    registry.add(xlarge_platform::actions::definitions())?;
    Ok(World {
        db,
        handle,
        tenant,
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

fn a_file(name: &'static str, about: Option<&str>) -> NewAttachment<'static> {
    NewAttachment {
        name,
        content_type: "application/pdf",
        bytes: name.as_bytes().to_vec(),
        about: about.map(str::to_string),
        retention: Retention::Ordinary,
    }
}

/// The company a row stores, read straight from the database.
async fn stored_company(handle: &Handle, id: &str) -> Result<Option<String>> {
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE record::id(company) FROM type::record('attachment', $id)
             WHERE company != NONE",
        )
        .bind(("id", id.to_string()))
        .await?;
    let found: Vec<String> = response.take(0)?;
    Ok(found.into_iter().next())
}

fn names(listing: &serde_json::Value) -> Vec<String> {
    let mut names: Vec<String> = listing["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|row| row["name"].as_str().expect("a name").to_string())
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn a_member_of_one_company_lists_only_that_companys_files() -> Result<()> {
    let world = two_companies().await?;
    let ada = member(&world, "ada@example.com", Role::Operator, &["the"]).await?;
    files::attach(
        &world.handle,
        &world.store,
        &world.tenant,
        "owner",
        a_file("ours.pdf", Some("invoice:a1")),
    )
    .await?;
    files::attach(
        &world.handle,
        &world.store,
        &world.tenant,
        "owner",
        a_file("theirs.pdf", Some("invoice:b1")),
    )
    .await?;
    files::attach(
        &world.handle,
        &world.store,
        &world.tenant,
        "owner",
        a_file("lead.pdf", Some("crm_lead:c1")),
    )
    .await?;

    let listed = world
        .registry
        .call(&ada, "files.list", serde_json::json!({}))
        .await?;
    assert_eq!(names(&listed), vec!["ours.pdf".to_string()]);
    let on_theirs = world
        .registry
        .call(
            &ada,
            "files.list",
            serde_json::json!({ "about": "invoice:b1" }),
        )
        .await?;
    assert_eq!(names(&on_theirs), Vec::<String>::new());

    // The machine is open and still sees every company's file.
    let machine = Ctx::system(&world.db, &world.store, "acme").await?;
    let all = world
        .registry
        .call(&machine, "files.list", serde_json::json!({}))
        .await?;
    assert_eq!(
        names(&all),
        vec![
            "lead.pdf".to_string(),
            "ours.pdf".to_string(),
            "theirs.pdf".to_string()
        ]
    );
    Ok(())
}

#[tokio::test]
async fn another_companys_file_is_not_found_to_get_download_or_remove() -> Result<()> {
    let world = two_companies().await?;
    let mia = member(&world, "mia@example.com", Role::Manager, &["the"]).await?;
    let theirs = files::attach(
        &world.handle,
        &world.store,
        &world.tenant,
        "owner",
        a_file("theirs.pdf", Some("invoice:b1")),
    )
    .await?;
    let ours = files::attach(
        &world.handle,
        &world.store,
        &world.tenant,
        "owner",
        a_file("ours.pdf", Some("invoice:a1")),
    )
    .await?;

    let got = world
        .registry
        .call(&mia, "files.get", serde_json::json!({ "id": theirs.id }))
        .await
        .expect_err("another company's file");
    assert_eq!(got.code, "files.not_found");
    // What the download route reads after files.get.
    let read = files::read(mia.handle(), mia.files(), &theirs.id)
        .await
        .expect_err("another company's bytes");
    assert_eq!(read.code, "files.not_found");
    let removed = world
        .registry
        .call(&mia, "files.remove", serde_json::json!({ "id": theirs.id }))
        .await
        .expect_err("a manager of one company does not remove another's file");
    assert_eq!(removed.code, "files.not_found");
    assert!(
        files::get(&world.handle, &theirs.id).await.is_ok(),
        "the file is still there"
    );

    // Their own company's file still opens.
    let shown = world
        .registry
        .call(&mia, "files.get", serde_json::json!({ "id": ours.id }))
        .await?;
    assert_eq!(shown["name"], "ours.pdf");
    let (_, bytes) = files::read(mia.handle(), mia.files(), &ours.id).await?;
    assert_eq!(bytes, b"ours.pdf");
    Ok(())
}

#[tokio::test]
async fn the_list_does_not_name_a_file_whose_module_permission_the_reader_lacks() -> Result<()> {
    let world = two_companies().await?;
    let ada = member(&world, "ada@example.com", Role::Operator, &["the"]).await?;
    let held = files::attach(
        &world.handle,
        &world.store,
        &world.tenant,
        "owner",
        a_file("held.pdf", Some("invoice:a1")),
    )
    .await?;
    files::set_read_permission(&world.handle, &held.id, "inspection.retention").await?;
    files::attach(
        &world.handle,
        &world.store,
        &world.tenant,
        "owner",
        a_file("plain.pdf", Some("invoice:a1")),
    )
    .await?;

    let listed = world
        .registry
        .call(&ada, "files.list", serde_json::json!({}))
        .await?;
    assert_eq!(names(&listed), vec!["plain.pdf".to_string()]);
    let machine = Ctx::system(&world.db, &world.store, "acme").await?;
    let all = world
        .registry
        .call(&machine, "files.list", serde_json::json!({}))
        .await?;
    assert_eq!(
        names(&all),
        vec!["held.pdf".to_string(), "plain.pdf".to_string()]
    );
    Ok(())
}

/// The rule, written down in `docs/invariants.md` (platform): the company of the
/// record the file is about when that record is company-tagged, otherwise the
/// company the uploader is working in.
#[tokio::test]
async fn a_files_company_is_its_records_or_else_its_uploaders() -> Result<()> {
    let world = two_companies().await?;
    let bo = member(&world, "bo@example.com", Role::Operator, &["north"]).await?;

    let on_theirs = files::attach(
        &world.handle,
        &world.store,
        &world.tenant,
        "owner",
        a_file("b.pdf", Some("invoice:b1")),
    )
    .await?;
    assert_eq!(
        stored_company(&world.handle, &on_theirs.id)
            .await?
            .as_deref(),
        Some("north")
    );
    let on_a_lead = files::attach(
        &world.handle,
        &world.store,
        &world.tenant,
        "owner",
        a_file("c.pdf", Some("crm_lead:c1")),
    )
    .await?;
    assert_eq!(
        stored_company(&world.handle, &on_a_lead.id)
            .await?
            .as_deref(),
        Some("north")
    );
    // A tagged table this workspace does not have yet: the uploader's company.
    let on_no_table = files::attach(
        bo.handle(),
        bo.files(),
        &world.tenant,
        "bo",
        a_file("q.pdf", Some("stock_move:m1")),
    )
    .await?;
    assert_eq!(
        stored_company(&world.handle, &on_no_table.id)
            .await?
            .as_deref(),
        Some("north")
    );
    // A partner is not company-tagged: the uploader's company.
    let on_a_partner = files::attach(
        bo.handle(),
        bo.files(),
        &world.tenant,
        "bo",
        a_file("p.pdf", Some("partner:p1")),
    )
    .await?;
    assert_eq!(
        stored_company(&world.handle, &on_a_partner.id)
            .await?
            .as_deref(),
        Some("north")
    );
    // A form's upload is about nothing yet; when it is kept on a tagged
    // record, it moves to that record's company.
    let loose = files::attach(
        &world.handle,
        &world.store,
        &world.tenant,
        "owner",
        a_file("l.pdf", None),
    )
    .await?;
    assert_eq!(
        stored_company(&world.handle, &loose.id).await?.as_deref(),
        Some("the")
    );
    files::set_about(&world.handle, &loose.id, Some("invoice:b1")).await?;
    assert_eq!(
        stored_company(&world.handle, &loose.id).await?.as_deref(),
        Some("north")
    );
    Ok(())
}

#[tokio::test]
async fn a_member_cannot_attach_a_file_to_another_companys_record() -> Result<()> {
    let world = two_companies().await?;
    let ada = member(&world, "ada@example.com", Role::Operator, &["the"]).await?;
    let refused = files::attach(
        ada.handle(),
        ada.files(),
        &world.tenant,
        "ada",
        a_file("x.pdf", Some("invoice:b1")),
    )
    .await
    .expect_err("invoice:b1 is north's");
    assert_eq!(refused.code, "identity.not_in_company");

    let loose = files::attach(
        ada.handle(),
        ada.files(),
        &world.tenant,
        "ada",
        a_file("y.pdf", None),
    )
    .await?;
    let moved = files::set_about(ada.handle(), &loose.id, Some("invoice:b1"))
        .await
        .expect_err("a file of the is not moved onto north's record");
    assert_eq!(moved.code, "identity.not_in_company");
    Ok(())
}

#[tokio::test]
async fn a_portal_session_reaches_no_files_action() -> Result<()> {
    let world = two_companies().await?;
    let theirs = files::attach(
        &world.handle,
        &world.store,
        &world.tenant,
        "owner",
        a_file("theirs.pdf", Some("invoice:b1")),
    )
    .await?;
    let (portal, _) = identity::open_portal_session(&world.handle, "partner:p1").await?;
    let portal = Ctx::open(&world.db, &world.store, "acme", &portal).await?;
    assert_eq!(portal.principal().kind, "portal");
    for (action, input) in [
        ("files.list", serde_json::json!({})),
        ("files.get", serde_json::json!({ "id": theirs.id })),
        ("files.remove", serde_json::json!({ "id": theirs.id })),
    ] {
        let refused = world
            .registry
            .call(&portal, action, input)
            .await
            .expect_err("a portal is not a files reader");
        assert_eq!(refused.status, 403, "{action}: {}", refused.code);
    }
    Ok(())
}

/// How a workspace from before attachments carried a company reaches this
/// build.
#[derive(Clone, Copy, Debug)]
enum Arrives {
    /// The field defined, its rows without it, the schema a version back.
    FieldThere,
    /// Upgraded in place from a build that never defined the field: nothing
    /// records that the field was looked at.
    NeverHadIt,
    /// Restored from a takeout of such a build, which says nothing about what
    /// was applied.
    Restored,
}

/// A workspace upgraded from before attachments carried a company: each old
/// row takes the company of its tagged record, or its uploader's only
/// company, or `company:the` — never the workspace's first for every row.
#[tokio::test]
async fn an_upgrade_gives_every_existing_file_its_company() -> Result<()> {
    for arrives in [Arrives::FieldThere, Arrives::NeverHadIt, Arrives::Restored] {
        an_old_workspace_gives_every_file_its_company(arrives).await?;
    }
    Ok(())
}

async fn an_old_workspace_gives_every_file_its_company(arrives: Arrives) -> Result<()> {
    let world = two_companies().await?;
    let h = &world.handle;
    let bo = identity::create_user(
        h,
        NewUser {
            email: "bo@example.com".into(),
            name: "Bo".into(),
            role: Role::Operator,
            password: None,
        },
    )
    .await?;
    identity::add_company_member(h, "north", &bo.id).await?;
    let both = identity::create_user(
        h,
        NewUser {
            email: "both@example.com".into(),
            name: "Both".into(),
            role: Role::Operator,
            password: None,
        },
    )
    .await?;
    identity::add_company_member(h, "the", &both.id).await?;
    identity::add_company_member(h, "north", &both.id).await?;

    let on_b = files::attach(
        h,
        &world.store,
        &world.tenant,
        "owner",
        a_file("b.pdf", Some("invoice:b1")),
    )
    .await?;
    let on_lead = files::attach(
        h,
        &world.store,
        &world.tenant,
        "owner",
        a_file("c.pdf", Some("crm_lead:c1")),
    )
    .await?;
    let on_gone = files::attach(
        h,
        &world.store,
        &world.tenant,
        "owner",
        a_file("g.pdf", Some("invoice:gone")),
    )
    .await?;
    let by_bo = files::attach(
        h,
        &world.store,
        &world.tenant,
        &bo.id,
        a_file("p.pdf", Some("partner:p1")),
    )
    .await?;
    let by_both = files::attach(
        h,
        &world.store,
        &world.tenant,
        &both.id,
        a_file("q.pdf", None),
    )
    .await?;
    // As an older build wrote them: no company, and the schema one version back.
    h.conn()
        .query("UPDATE attachment SET company = NONE;")
        .await?
        .check()
        .expect("rows as an older build wrote them");
    if !matches!(arrives, Arrives::FieldThere) {
        h.conn()
            .query(
                "REMOVE FIELD company ON attachment;
                 DELETE type::record('_default_filled', ['attachment', 'company']);",
            )
            .await?
            .check()
            .expect("a build that never had the field");
    }
    if matches!(arrives, Arrives::Restored) {
        xlarge_platform::schema::carried_before(h, &["identity".into()]).await?;
    } else {
        h.conn()
            .query("UPDATE type::record('_schema_version', 'identity') SET version = 97;")
            .await?
            .check()
            .expect("the schema one version back");
    }
    assert_eq!(stored_company(h, &on_b.id).await.expect("read back"), None);

    identity::migrate(h).await.expect("the upgrade");
    assert_eq!(
        stored_company(h, &on_b.id).await?.as_deref(),
        Some("north"),
        "{arrives:?}"
    );
    assert_eq!(
        stored_company(h, &on_lead.id).await?.as_deref(),
        Some("north"),
        "{arrives:?}"
    );
    assert_eq!(
        stored_company(h, &on_gone.id).await?.as_deref(),
        Some("the"),
        "{arrives:?}"
    );
    assert_eq!(
        stored_company(h, &by_bo.id).await?.as_deref(),
        Some("north"),
        "{arrives:?}"
    );
    assert_eq!(
        stored_company(h, &by_both.id).await?.as_deref(),
        Some("the"),
        "{arrives:?}"
    );

    // A second migration finds nothing to do and moves nothing.
    identity::migrate(h).await?;
    assert_eq!(
        stored_company(h, &by_bo.id).await?.as_deref(),
        Some("north"),
        "{arrives:?}"
    );
    Ok(())
}
