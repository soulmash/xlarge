//! Registration questions and the answers stored on a registration (spec 190).

use xlarge_module_company_events::agenda;
use xlarge_module_company_events::model::{
    EventChange, GivenAnswer, NewEvent, NewQuestion, NewTicketType, NewType, NewTypeQuestion,
};
use xlarge_module_company_events::questions;
use xlarge_module_company_events::tickets;
use xlarge_module_company_events::types;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::report::{Column, Table, to_csv};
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

fn meeting(title: &str) -> NewEvent {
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

fn question(
    event: &str,
    prompt: &str,
    kind: &str,
    scope: &str,
    choices: Option<&str>,
) -> NewQuestion {
    NewQuestion {
        id: event.into(),
        prompt: prompt.into(),
        kind: kind.into(),
        scope: scope.into(),
        choices: choices.map(str::to_string),
    }
}

#[tokio::test]
async fn a_registration_stores_each_kind_of_answer_and_the_export_lists_them() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let event = agenda::create(&manager, meeting("Open day")).await?;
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
    let notes = questions::add(
        &manager,
        question(
            &event.row.id,
            "Anything we should know?",
            "text",
            "registration",
            None,
        ),
    )
    .await?;
    let meal = questions::add(
        &manager,
        question(
            &event.row.id,
            "Which meal?",
            "one",
            "attendee",
            Some("Meat, Vegetarian"),
        ),
    )
    .await?;
    let days = questions::add(
        &manager,
        question(
            &event.row.id,
            "Which days?",
            "several",
            "registration",
            Some("Monday, Tuesday, Wednesday"),
        ),
    )
    .await?;
    assert_eq!(notes.row.scope, "registration");
    assert_eq!(meal.row.scope, "attendee");
    assert_eq!(meal.choices_line, "Meat, Vegetarian");

    let joined = tickets::register_answered(
        &handle,
        tickets_for(&free.id, "Ada", "ada@example.com"),
        &[
            GivenAnswer {
                question: notes.row.id.clone(),
                attendee: None,
                text: Some("No nuts".into()),
                choice: None,
                choices: Vec::new(),
            },
            GivenAnswer {
                question: meal.row.id.clone(),
                attendee: Some("Ada".into()),
                text: None,
                choice: Some("Vegetarian".into()),
                choices: Vec::new(),
            },
            GivenAnswer {
                question: meal.row.id.clone(),
                attendee: Some("Ben".into()),
                text: None,
                choice: Some("Meat".into()),
                choices: Vec::new(),
            },
            GivenAnswer {
                question: days.row.id.clone(),
                attendee: None,
                text: None,
                choice: None,
                choices: vec!["Monday".into(), "Wednesday".into()],
            },
        ],
    )
    .await?;
    assert_eq!(joined.name, "Ada");
    assert_eq!(joined.state, "confirmed");

    let listed = questions::answers_of(&handle, &event.row.id).await?;
    assert_eq!(listed.len(), 4);
    let find = |prompt: &str, attendee: &str| {
        listed
            .iter()
            .find(|row| row.prompt == prompt && row.attendee == attendee)
            .unwrap_or_else(|| panic!("{prompt} for {attendee}"))
    };
    let note = find("Anything we should know?", "");
    assert_eq!(note.scope, "registration");
    assert_eq!(note.kind, "text");
    assert_eq!(note.answer, "No nuts");
    assert_eq!(note.email, "ada@example.com");
    let ada = find("Which meal?", "Ada");
    assert_eq!(ada.scope, "attendee");
    assert_eq!(ada.answer, "Vegetarian");
    let ben = find("Which meal?", "Ben");
    assert_eq!(ben.answer, "Meat");
    assert_eq!(ben.registration, joined.id);
    let which = find("Which days?", "");
    assert_eq!(which.kind, "several");
    assert_eq!(which.answer, "Monday, Wednesday");

    let values = listed
        .iter()
        .map(serde_json::to_value)
        .collect::<std::result::Result<Vec<_>, _>>()
        .expect("the rows");
    let csv = to_csv(&Table::new(
        "Answers",
        vec![
            Column::new("name", "Name"),
            Column::new("email", "E-mail"),
            Column::new("scope", "Asked of"),
            Column::new("attendee", "Attendee"),
            Column::new("prompt", "Question"),
            Column::new("answer", "Answer"),
        ],
        values,
    ));
    assert!(csv.contains("Ada"), "{csv}");
    assert!(csv.contains("ada@example.com"), "{csv}");
    assert!(csv.contains("No nuts"), "{csv}");
    assert!(csv.contains("Vegetarian"), "{csv}");
    assert!(csv.contains("Monday, Wednesday"), "{csv}");
    assert!(
        include_str!("../surfaces/event.toml")
            .contains("export:company_events.event?shape=csv&table=registration_answers"),
        "the event screen exports the answer table"
    );

    let before = tickets::registrations(&handle, &event.row.id).await?.len();
    let refused = tickets::register_answered(
        &handle,
        tickets_for(&free.id, "Cem", "cem@example.com"),
        &[GivenAnswer {
            question: meal.row.id.clone(),
            attendee: Some("Cem".into()),
            text: None,
            choice: Some("Fish".into()),
            choices: Vec::new(),
        }],
    )
    .await
    .expect_err("a choice has to be one of the question's");
    assert_eq!(refused.code, "company_events.answer_not_a_choice");
    let refused = tickets::register_answered(
        &handle,
        tickets_for(&free.id, "Deniz", "deniz@example.com"),
        &[],
    )
    .await
    .expect_err("every question is answered");
    assert_eq!(refused.code, "company_events.answers_needed");
    assert_eq!(
        tickets::registrations(&handle, &event.row.id).await?.len(),
        before,
        "a refused answer writes no registration"
    );
    Ok(())
}

fn tickets_for(
    ticket: &str,
    name: &str,
    email: &str,
) -> xlarge_module_company_events::model::Registering {
    xlarge_module_company_events::model::Registering {
        ticket: ticket.into(),
        name: name.into(),
        email: email.into(),
    }
}

#[tokio::test]
async fn a_type_copies_its_questions_onto_the_event() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let kind = types::create(
        &manager,
        NewType {
            name: "Briefing".into(),
            seat_limit: 20,
        },
    )
    .await?;
    types::add_question(
        &manager,
        NewTypeQuestion {
            event_type: kind.id.clone(),
            prompt: "Company?".into(),
            kind: "text".into(),
            scope: "registration".into(),
            choices: None,
        },
    )
    .await?;
    let event = agenda::create(
        &manager,
        NewEvent {
            event_type: Some(kind.id.clone()),
            ..meeting("Morning briefing")
        },
    )
    .await?;
    let copied = questions::of_event(&handle, &event.row.id).await?;
    assert_eq!(copied.len(), 1);
    assert_eq!(copied[0].row.prompt, "Company?");
    assert_eq!(copied[0].row.scope, "registration");
    Ok(())
}

#[tokio::test]
async fn the_table_refuses_an_answer_that_does_not_fit_and_an_old_row_is_kept() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let event = agenda::create(&manager, meeting("Open day")).await?;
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
    let kept = tickets::register(&handle, tickets_for(&free.id, "Ada", "ada@example.com")).await?;
    let meal = questions::add(
        &manager,
        question(
            &event.row.id,
            "Which meal?",
            "one",
            "attendee",
            Some("Meat, Vegetarian"),
        ),
    )
    .await?;
    let refused = handle
        .conn()
        .query(
            "CREATE event_question_answer SET
                 event = type::record('event', $event),
                 registration = type::record('event_registration', $registration),
                 question = type::record('event_question', $question),
                 attendee = 'Ada', picked = 'Fish', picked_many = [];",
        )
        .bind(("event", event.row.id.clone()))
        .bind(("registration", kept.id.clone()))
        .bind(("question", meal.row.id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)
        .expect_err("a choice outside the list is refused");
    assert_eq!(refused.code, "company_events.answer_not_a_choice");

    handle
        .conn()
        .query("UPDATE _schema_version:company_events SET version = 12, fingerprint = NONE;")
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
    assert_eq!(
        questions::of_event(&handle, &event.row.id).await?[0]
            .row
            .prompt,
        "Which meal?",
        "the question is kept"
    );
    let done = agenda::update(
        &manager,
        EventChange {
            id: event.row.id.clone(),
            version: agenda::row(&handle, &event.row.id).await?.version,
            title: None,
            place: None,
            note: None,
            state: Some("done".into()),
        },
    )
    .await?;
    assert_eq!(done.row.state, "done");
    let refused = questions::add(
        &manager,
        question(&event.row.id, "Too late?", "text", "registration", None),
    )
    .await
    .expect_err("a finished event takes no new question");
    assert_eq!(refused.code, "company_events.question_while_open");
    Ok(())
}
