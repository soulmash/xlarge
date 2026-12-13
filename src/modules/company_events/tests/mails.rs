//! Event mails on a schedule (spec 190): once per registration, through the
//! platform's mail templates and outgoing mail.

use std::future::Future;
use std::pin::Pin;

use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_module_company_events::agenda;
use xlarge_module_company_events::mails;
use xlarge_module_company_events::model::{
    EventChange, NewEvent, NewEventMail, NewTicketType, NewType, NewTypeMail, Registering,
};
use xlarge_module_company_events::tickets;
use xlarge_module_company_events::types;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::jobs;
use xlarge_platform::mail_templates::{Ask, Filled, Known, MailTemplates};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant;

/// After the past fixture and before the June 2027 one, so what is due is a
/// fact about the fixtures and not about the day the test runs.
const FIXED_NOW: &str = "2027-01-15T09:00:00Z";

async fn fresh() -> Result<Db> {
    Ok(Db::in_memory()
        .await?
        .with_clock(Clock::fixed(FIXED_NOW).expect("an instant")))
}

struct StandIn;

impl MailTemplates for StandIn {
    fn fill<'a>(
        &'a self,
        _ctx: &'a Ctx,
        asked: &'a Ask,
    ) -> Pin<Box<dyn Future<Output = Result<Option<Filled>>> + Send + 'a>> {
        let template = asked.template.to_string();
        let about = asked.about.to_string();
        Box::pin(async move {
            Ok(Some(Filled {
                id: template.clone(),
                title: "Welcome".into(),
                language: "en".into(),
                subject: Some(format!("{template}|{about}")),
                body: format!("filled|{template}|{about}"),
                missing: Vec::new(),
            }))
        })
    }

    fn of_kind<'a>(
        &'a self,
        _ctx: &'a Ctx,
        _kind: &'a str,
        _language: Option<&'a str>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Known>>> + Send + 'a>> {
        Box::pin(async move { Ok(Vec::new()) })
    }
}

static STAND_IN: StandIn = StandIn;

fn templates() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = xlarge_platform::mail_templates::wire(&STAND_IN);
    });
}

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

fn future(title: &str) -> NewEvent {
    NewEvent {
        title: title.into(),
        starts_at: Some("2027-06-01T09:30".into()),
        ends_at: Some("2027-06-01T18:00".into()),
        day: None,
        place: Some("Hall".into()),
        note: None,
        audience: None,
        department: None,
        team: None,
        event_type: None,
    }
}

fn past(title: &str) -> NewEvent {
    NewEvent {
        title: title.into(),
        starts_at: Some("2026-10-20T09:30".into()),
        ends_at: Some("2026-10-20T11:00".into()),
        day: None,
        place: Some("Room 2".into()),
        note: None,
        audience: None,
        department: None,
        team: None,
        event_type: None,
    }
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Outbox {
    kind: String,
    about: String,
    address: String,
    subject: String,
    body: String,
    state: String,
}

async fn outbox(handle: &Handle) -> Result<Vec<Outbox>> {
    let mut found = handle
        .conn()
        .query(
            "SELECT kind, about, address, subject, body, state FROM mail
             WHERE kind = 'company_events.mail' ORDER BY created_at, id",
        )
        .await
        .map_err(AppError::from)?;
    found.take(0).map_err(AppError::from)
}

#[tokio::test]
async fn a_scheduled_mail_is_queued_once_per_registration() -> Result<()> {
    templates();
    let db = fresh().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    xlarge_module_company_events::seed(&handle).await?;
    let job = jobs::get(&handle, "company_events.send_mails")
        .await?
        .expect("the hourly mail job");
    assert_eq!(job.action, "company_events.send_due");
    assert_eq!(job.schedule, "every");
    assert_eq!(job.every_seconds, Some(3600));

    let kind = types::create(
        &manager,
        NewType {
            name: "Conference".into(),
            seat_limit: 80,
        },
    )
    .await?;
    types::add_mail(
        &manager,
        NewTypeMail {
            event_type: kind.id.clone(),
            moment: "after_registration".into(),
            offset_n: 0,
            offset_unit: "hours".into(),
            template: "event-welcome".into(),
        },
    )
    .await?;
    types::add_mail(
        &manager,
        NewTypeMail {
            event_type: kind.id.clone(),
            moment: "before_event".into(),
            offset_n: 1,
            offset_unit: "hours".into(),
            template: "event-soon".into(),
        },
    )
    .await?;
    let event = agenda::create(
        &manager,
        NewEvent {
            event_type: Some(kind.id),
            ..future("June conference")
        },
    )
    .await?;
    let schedules = mails::of_event(&handle, &event.row.id).await?;
    assert_eq!(
        schedules.len(),
        2,
        "the type's mails are copied onto the event"
    );
    let welcome = schedules
        .iter()
        .find(|mail| mail.template == "event-welcome")
        .expect("the welcome schedule");

    let free = tickets::create_ticket_type(
        &manager,
        &event.row.id,
        NewTicketType {
            name: "Free".into(),
            price_kurus: 0,
            seat_limit: 10,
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
            seat_limit: 10,
            sale_from: None,
            sale_until: None,
        },
    )
    .await?;
    let ada = tickets::register(
        &handle,
        Registering {
            ticket: free.id.clone(),
            name: "Ada".into(),
            email: "ada@example.com".into(),
        },
    )
    .await?;
    assert_eq!(ada.state, "confirmed");
    let bea = tickets::register(
        &handle,
        Registering {
            ticket: free.id.clone(),
            name: "Bea".into(),
            email: "bea@example.com".into(),
        },
    )
    .await?;
    tickets::cancel(&handle, &bea.id).await?;
    let cem = tickets::register(
        &handle,
        Registering {
            ticket: paid.id,
            name: "Cem".into(),
            email: "cem@example.com".into(),
        },
    )
    .await?;
    assert_eq!(cem.state, "pending_payment");

    let earlier = agenda::create(&manager, past("Open day")).await?;
    mails::add(
        &manager,
        NewEventMail {
            id: earlier.row.id.clone(),
            moment: "after_event".into(),
            offset_n: 0,
            offset_unit: "days".into(),
            template: "event-thanks".into(),
        },
    )
    .await?;
    let deniz = tickets::register(
        &handle,
        Registering {
            ticket: tickets::create_ticket_type(
                &manager,
                &earlier.row.id,
                NewTicketType {
                    name: "Free".into(),
                    price_kurus: 0,
                    seat_limit: 5,
                    sale_from: None,
                    sale_until: None,
                },
            )
            .await?
            .id,
            name: "Deniz".into(),
            email: "deniz@example.com".into(),
        },
    )
    .await?;

    let mut registry = Registry::new();
    registry.add(xlarge_module_company_events::actions::definitions())?;
    let machine = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    jobs::run_now(&handle, "company_events.send_mails").await?;
    let pass = jobs::tick(&machine, &registry, "Europe/Istanbul", "runner-1").await?;
    assert_eq!((pass.ran, pass.failed), (1, 0));

    let sent = outbox(&handle).await?;
    assert_eq!(
        sent.len(),
        2,
        "Ada's welcome and Deniz's thanks, and nothing else"
    );
    let ada_mail = sent
        .iter()
        .find(|mail| mail.about == format!("{}:{}", welcome.id, ada.id))
        .expect("Ada's welcome");
    assert_eq!(ada_mail.kind, "company_events.mail");
    assert_eq!(ada_mail.address, "ada@example.com");
    assert_eq!(ada_mail.state, "waiting");
    assert_eq!(ada_mail.subject, format!("event-welcome|{}", ada.id));
    assert_eq!(ada_mail.body, format!("filled|event-welcome|{}", ada.id));
    assert!(
        sent.iter()
            .any(|mail| mail.body == format!("filled|event-thanks|{}", deniz.id))
    );
    assert!(sent.iter().all(|mail| !mail.body.contains("event-soon")));
    assert!(sent.iter().all(|mail| mail.address != "bea@example.com"));
    assert!(sent.iter().all(|mail| mail.address != "cem@example.com"));

    let again = mails::send_due(&manager).await?;
    assert_eq!(again.queued, 0);
    assert_eq!(
        outbox(&handle).await?.len(),
        2,
        "a second pass queues nothing"
    );

    let refused = handle
        .conn()
        .query(
            "CREATE event_mail_sent SET
                 event = type::record('event', $event),
                 schedule = type::record('event_mail', $schedule),
                 registration = type::record('event_registration', $registration);",
        )
        .bind(("event", event.row.id.clone()))
        .bind(("schedule", welcome.id.clone()))
        .bind(("registration", ada.id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)
        .expect_err("one registration is written once for a schedule");
    assert_eq!(refused.code, "db.duplicate");
    Ok(())
}

#[tokio::test]
async fn an_older_workspace_keeps_its_events_when_mail_schedules_arrive() -> Result<()> {
    let db = fresh().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let event = agenda::create(&manager, past("Kept")).await?;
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
        .query("UPDATE _schema_version:company_events SET version = 13, fingerprint = NONE;")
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
    let scheduled = mails::add(
        &manager,
        NewEventMail {
            id: event.row.id.clone(),
            moment: "after_registration".into(),
            offset_n: 0,
            offset_unit: "hours".into(),
            template: "event-welcome".into(),
        },
    )
    .await?;
    assert_eq!(scheduled.template, "event-welcome");
    let done = agenda::update(
        &manager,
        EventChange {
            id: event.row.id,
            version: agenda::row(&handle, &scheduled.event).await?.version,
            title: None,
            place: None,
            note: None,
            state: Some("done".into()),
        },
    )
    .await?;
    assert_eq!(done.row.state, "done");
    Ok(())
}
