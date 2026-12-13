//! Badges (spec 190): one page per confirmed attendee, with the name, the
//! company, the ticket and a QR of the ticket code, and a print-all page of
//! every confirmed attendee.

use xlarge_catalog::SurfaceDef;
use xlarge_module_company_events::agenda;
use xlarge_module_company_events::badges;
use xlarge_module_company_events::model::{NewEvent, NewTicketType, Registering};
use xlarge_module_company_events::tickets;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::report::{self, Column, Table};
use xlarge_platform::tenant;

async fn workspace(db: &Db, key: &str) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: Some("Europe/Istanbul".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["company_events", "teams", "employees", "departments"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_teams::migrate(&handle).await?;
    xlarge_module_company_events::migrate(&handle).await?;
    Ok(handle)
}

async fn signed_in(db: &Db, handle: &Handle, key: &str, email: &str, role: Role) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: email.into(),
            name: email.split('@').next().unwrap_or(email).into(),
            role,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), key, &grant.token).await
}

fn columns_of(surface: &str) -> Vec<String> {
    let def = SurfaceDef::parse(surface).expect("a screen");
    def.components
        .iter()
        .find_map(|component| component.properties.get("columns"))
        .and_then(|columns| columns.as_array())
        .expect("columns")
        .iter()
        .map(|column| {
            column
                .get("field")
                .and_then(|field| field.as_str())
                .expect("a field")
                .to_string()
        })
        .collect()
}

#[tokio::test]
async fn a_badge_shows_name_company_ticket_and_qr_and_print_all_lists_the_confirmed() -> Result<()>
{
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let staff = signed_in(&db, &handle, "acme", "sam@example.com", Role::Staff).await?;
    let event = agenda::create(
        &manager,
        NewEvent {
            title: "Open day".into(),
            starts_at: Some("2026-10-20T09:30".into()),
            ends_at: Some("2026-10-20T17:00".into()),
            day: None,
            place: Some("Hall".into()),
            note: None,
            audience: None,
            department: None,
            team: None,
            event_type: None,
        },
    )
    .await?;
    let day = tickets::create_ticket_type(
        &manager,
        &event.row.id,
        NewTicketType {
            name: "Day pass".into(),
            price_kurus: 0,
            seat_limit: 5,
            sale_from: None,
            sale_until: None,
        },
    )
    .await?;
    let paid = tickets::create_ticket_type(
        &manager,
        &event.row.id,
        NewTicketType {
            name: "Paid".into(),
            price_kurus: 15_000,
            seat_limit: 5,
            sale_from: None,
            sale_until: None,
        },
    )
    .await?;
    let solo = tickets::create_ticket_type(
        &manager,
        &event.row.id,
        NewTicketType {
            name: "Solo".into(),
            price_kurus: 0,
            seat_limit: 1,
            sale_from: None,
            sale_until: None,
        },
    )
    .await?;
    let ada = tickets::register(
        &handle,
        Registering {
            ticket: day.id.clone(),
            name: "Ada".into(),
            email: "ada@example.com".into(),
        },
    )
    .await?;
    let bea = tickets::register(
        &handle,
        Registering {
            ticket: day.id.clone(),
            name: "Bea".into(),
            email: "bea@example.com".into(),
        },
    )
    .await?;
    let cem = tickets::register(
        &handle,
        Registering {
            ticket: paid.id,
            name: "Cem".into(),
            email: "cem@example.com".into(),
        },
    )
    .await?;
    let deniz = tickets::register(
        &handle,
        Registering {
            ticket: solo.id.clone(),
            name: "Deniz".into(),
            email: "deniz@example.com".into(),
        },
    )
    .await?;
    let ece = tickets::register(
        &handle,
        Registering {
            ticket: solo.id,
            name: "Ece".into(),
            email: "ece@example.com".into(),
        },
    )
    .await?;
    tickets::cancel_for(&manager, &bea.id).await?;
    let code = deniz.ticket_code.clone().expect("a ticket code");
    tickets::check_in(&manager, &code).await?;
    assert_eq!(ada.state, "confirmed");
    assert_eq!(cem.state, "pending_payment");
    assert_eq!(ece.state, "waiting");

    let ada = badges::set_company(&manager, &ada.id, "  Northwind  ").await?;
    assert_eq!(ada.name, "Ada");
    assert_eq!(ada.company, "Northwind");
    assert_eq!(ada.ticket, "Day pass");
    assert_eq!(
        ada.code,
        tickets::registration(&handle, &ada.id)
            .await?
            .ticket_code
            .unwrap()
    );

    let refused = badges::set_company(&staff, &ada.id, "Other")
        .await
        .expect_err("not the organiser");
    assert_eq!(refused.code, "company_events.not_yours");
    let pending = badges::set_company(&manager, &cem.id, "Waiting Co")
        .await
        .expect_err("not confirmed");
    assert_eq!(pending.code, "company_events.no_badge");
    let blank = badges::set_company(&manager, &ada.id, "   ")
        .await
        .expect_err("a company has a name");
    assert_eq!(blank.code, "company_events.company_needed");

    let printed = badges::of_event(&manager, &event.row.id).await?;
    assert_eq!(
        printed
            .iter()
            .map(|row| row.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Ada", "Deniz"],
        "print-all lists every confirmed attendee, including one already in"
    );
    assert!(
        printed
            .iter()
            .all(|row| row.name != "Bea" && row.name != "Cem" && row.name != "Ece")
    );
    let deniz_badge = printed
        .iter()
        .find(|row| row.name == "Deniz")
        .expect("Deniz");
    assert_eq!(deniz_badge.company, "");
    assert_eq!(deniz_badge.ticket, "Solo");
    assert_eq!(deniz_badge.code, code);

    let columns = vec!["code", "name", "company", "ticket"];
    assert_eq!(
        columns_of(include_str!("../surfaces/badges.toml")),
        columns,
        "print-all's first column is the QR"
    );
    assert_eq!(
        columns_of(include_str!("../surfaces/badge.toml")),
        columns,
        "one badge's first column is the QR"
    );
    let table = Table::new(
        "Badges",
        vec![
            Column::new("code", "Ticket code"),
            Column::new("name", "Name"),
            Column::new("company", "Company"),
            Column::new("ticket", "Ticket"),
        ],
        printed
            .iter()
            .map(|row| serde_json::to_value(row).expect("a badge"))
            .collect(),
    );
    let laid = report::labels(&table).expect("one page each");
    assert_eq!(laid.pages().len(), 2);
    let bytes = report::to_labels(&table).expect("a pdf");
    assert_eq!(&bytes[..5], b"%PDF-");
    let one = badges::one(&manager, &ada.id).await?;
    let one_table = Table::new(
        "Badge",
        vec![
            Column::new("code", "Ticket code"),
            Column::new("name", "Name"),
            Column::new("company", "Company"),
            Column::new("ticket", "Ticket"),
        ],
        vec![serde_json::to_value(&one).expect("one badge")],
    );
    assert_eq!(
        report::labels(&one_table).expect("one page").pages().len(),
        1
    );
    let qr = String::from_utf8(report::qr_svg(&one.code).expect("a qr")).expect("text");
    assert!(qr.contains("<svg"), "the ticket code is drawn as a QR");
    let other = String::from_utf8(report::qr_svg(&deniz_badge.code).expect("a qr")).expect("text");
    assert_ne!(qr, other);

    let again = badges::of_event(&manager, &event.row.id).await?;
    assert_eq!(again.len(), printed.len());
    Ok(())
}

#[tokio::test]
async fn an_older_workspace_keeps_its_registrations_when_badge_companies_arrive() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let event = agenda::create(
        &manager,
        NewEvent {
            title: "Kept".into(),
            starts_at: Some("2026-10-20T09:30".into()),
            ends_at: None,
            day: None,
            place: None,
            note: None,
            audience: None,
            department: None,
            team: None,
            event_type: None,
        },
    )
    .await?;
    let free = tickets::create_ticket_type(
        &manager,
        &event.row.id,
        NewTicketType {
            name: "Free".into(),
            price_kurus: 0,
            seat_limit: 5,
            sale_from: None,
            sale_until: None,
        },
    )
    .await?;
    let kept = tickets::register(
        &handle,
        Registering {
            ticket: free.id,
            name: "Ada".into(),
            email: "ada@example.com".into(),
        },
    )
    .await?;
    handle
        .conn()
        .query("UPDATE _schema_version:company_events SET version = 14, fingerprint = NONE;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    assert!(
        xlarge_module_company_events::migrate(&handle).await?,
        "an older workspace is brought forward"
    );
    let still = tickets::registration(&handle, &kept.id).await?;
    assert_eq!(still.name, "Ada");
    assert_eq!(still.state, "confirmed");
    assert_eq!(still.company, None);
    let badge = badges::set_company(&manager, &kept.id, "Northwind").await?;
    assert_eq!(badge.company, "Northwind");
    Ok(())
}
