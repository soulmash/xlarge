//! Leave (spec 178): configurable types with the Turkish
//! Labour Law's paid leaves sown, allocations with their document, hourly
//! leave, two-step approval, and a least number of days. An old request still
//! reads with its four fixed word.

use rust_decimal::Decimal;
use xlarge_module_attendance::model::{Asking, At, NewAllocation, NewLeaveType};
use xlarge_module_attendance::{leave, leave_types};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::{NewAttachment, Retention, Store};
use xlarge_platform::identity::{self, NewUser, Role};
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
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_attendance::migrate(&handle).await?;
    xlarge_module_attendance::seed(&handle).await?;
    xlarge_platform::entitlement::grant(db, key, "attendance", None, None).await?;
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

fn d(text: &str) -> Decimal {
    Decimal::from_str_exact(text).expect("a decimal")
}

fn asking(kind: &str, from: &str, to: &str) -> Asking {
    Asking {
        kind: kind.into(),
        from: from.into(),
        to: to.into(),
        unit: None,
        from_time: None,
        to_time: None,
        half_first: None,
        half_last: None,
        note: None,
        delegate: None,
    }
}

#[tokio::test]
async fn the_paid_leaves_are_sown_and_an_owner_adds_one() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;

    let types = leave_types::types(&handle, true).await?;
    let annual = types
        .iter()
        .find(|one| one.key == "annual")
        .expect("annual");
    assert_eq!(annual.steps, 2);
    assert_eq!(annual.mandatory_days, 1);
    assert!(annual.paid);
    let marriage = types
        .iter()
        .find(|one| one.key == "marriage")
        .expect("marriage");
    assert!(marriage.requires_document);
    assert_eq!(marriage.mandatory_days, 3);
    assert!(types.iter().any(|one| one.key == "maternity"));
    assert!(types.iter().any(|one| one.key == "paternity"));
    assert!(
        !types
            .iter()
            .find(|one| one.key == "unpaid")
            .expect("unpaid")
            .paid
    );

    // The owner adds one: two approvals and at least three days a request.
    let made = leave_types::save(
        &manager,
        NewLeaveType {
            key: "pilgrimage".into(),
            name: "Pilgrimage leave".into(),
            paid: Some(true),
            requires_document: Some(false),
            steps: Some(2),
            mandatory_days: Some(3),
            annual_days: Some(d("10")),
            active: None,
            position: Some(9),
        },
    )
    .await?;
    assert_eq!(made.steps, 2);
    assert_eq!(made.mandatory_days, 3);
    assert_eq!(made.annual_days, d("10"));
    Ok(())
}

#[tokio::test]
async fn a_two_step_leave_is_approved_by_two_and_honours_its_mandatory_days() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let first = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let second = signed_in(&db, &handle, "acme", "max@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;

    leave_types::save(
        &first,
        NewLeaveType {
            key: "pilgrimage".into(),
            name: "Pilgrimage leave".into(),
            paid: Some(true),
            requires_document: Some(false),
            steps: Some(2),
            mandatory_days: Some(3),
            annual_days: Some(d("10")),
            active: None,
            position: Some(9),
        },
    )
    .await?;

    // Two working days is less than this type asks for.
    let short = leave::ask(&ada, asking("pilgrimage", "2026-11-16", "2026-11-17")).await;
    assert_eq!(
        short.expect_err("two days").code,
        "attendance.mandatory_days"
    );

    let asked = leave::ask(&ada, asking("pilgrimage", "2026-11-16", "2026-11-18")).await?;
    assert_eq!(asked.row.steps, 2);
    assert_eq!(asked.row.state, "asked");
    assert!(asked.awaiting);

    let first_yes = leave::approve(
        &first,
        At {
            id: asked.row.id.clone(),
            version: asked.row.version,
        },
    )
    .await?;
    assert_eq!(first_yes.row.state, "first_approved");
    assert_eq!(first_yes.row.first_by.as_deref(), Some("mia@example.com"));
    assert!(first_yes.awaiting);

    let done = leave::approve(
        &second,
        At {
            id: first_yes.row.id.clone(),
            version: first_yes.row.version,
        },
    )
    .await?;
    assert_eq!(done.row.state, "approved");
    assert!(!done.awaiting);

    // A third approval is refused: it is decided.
    let again = leave::approve(
        &second,
        At {
            id: done.row.id.clone(),
            version: done.row.version,
        },
    )
    .await;
    assert_eq!(again.expect_err("a third yes").code, "attendance.decided");
    Ok(())
}

#[tokio::test]
async fn an_hourly_leave_and_an_allocation_with_its_document() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;

    let mut asked = asking("sick", "2026-11-16", "2026-11-16");
    asked.unit = Some("hour".into());
    asked.from_time = Some("09:00".into());
    asked.to_time = Some("12:00".into());
    let hourly = leave::ask(&ada, asked).await?;
    assert_eq!(hourly.row.unit, "hour");
    assert_eq!(hourly.row.hours, Some(d("3")));
    assert_eq!(hourly.row.days, d("0.38"));
    assert_eq!(hourly.row.from_time.as_deref(), Some("09:00"));

    let paper = xlarge_platform::files::attach(
        &handle,
        ada.files(),
        ada.tenant(),
        ada.actor(),
        NewAttachment {
            name: "birth-certificate.pdf",
            content_type: "application/pdf",
            bytes: b"%PDF-1.4 a birth certificate".to_vec(),
            about: None,
            retention: Retention::Ordinary,
        },
    )
    .await?;
    let allocation = leave_types::allocate(
        &manager,
        NewAllocation {
            person: "ada@example.com".into(),
            leave_type: "maternity".into(),
            year: 2026,
            days: Some(d("112")),
            hours: None,
            document: Some(paper.id.clone()),
            note: None,
        },
    )
    .await?;
    assert_eq!(allocation.days, d("112"));
    assert_eq!(allocation.document.as_deref(), Some(paper.id.as_str()));
    assert_eq!(
        allocation.document_name.as_deref(),
        Some("birth-certificate.pdf")
    );
    assert_eq!(allocation.type_name.as_deref(), Some("maternity"));

    // The old four words still read: a row written before types existed has
    // no `leave_type` and is counted as it always was.
    handle
        .conn()
        .query(
            "CREATE leave_request:old SET person = type::record('app_user', $person),
                 kind = 'annual', from_day = '2026-11-16', to_day = '2026-11-16',
                 days = 1dec, state = 'approved';",
        )
        .bind(("person", ada.actor().to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    let old = leave::row(&handle, "old").await?;
    assert_eq!(old.kind, "annual");
    assert_eq!(old.leave_type, None);
    assert!(leave::on_leave(&handle, ada.actor(), "2026-11-16").await?);
    Ok(())
}

#[tokio::test]
async fn a_half_approved_leave_still_blocks_an_overlap() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Operator).await?;
    let asked = leave::ask(&ada, asking("annual", "2027-04-19", "2027-04-20")).await?;
    let first = leave::approve(
        &manager,
        At {
            id: asked.row.id.clone(),
            version: asked.row.version,
        },
    )
    .await?;
    assert_eq!(first.row.state, "first_approved");
    let overlap = leave::ask(&ada, asking("annual", "2027-04-20", "2027-04-21")).await;
    assert_eq!(
        overlap
            .expect_err("the first yes still holds the days")
            .code,
        "attendance.overlaps"
    );
    Ok(())
}
