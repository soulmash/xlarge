//! A quiz after a session (spec 190). The questions are read through the
//! port this module owns. Attendance is counted once per e-mail, and only
//! after the session has ended. A row from before the table stays.

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use xlarge_module_company_events::agenda;
use xlarge_module_company_events::model::{NewEvent, NewSession};
use xlarge_module_company_events::quiz::{self, QuizAsk, QuizSheet, TrackQuiz};
use xlarge_module_company_events::sessions;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

async fn workspace() -> Result<(Handle, Ctx)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-20T09:00:00Z").expect("an instant"));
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
    for module in ["company_events", "teams", "employees", "departments"] {
        xlarge_platform::entitlement::grant(&db, "acme", module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_teams::migrate(&handle).await?;
    xlarge_module_company_events::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "mia@example.com".into(),
            name: "Mia".into(),
            role: Role::Manager,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "mia@example.com", "a long enough password").await?;
    let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok((handle, ctx))
}

struct Fake {
    code: String,
    questions: Vec<QuizAsk>,
    asked: Mutex<Vec<String>>,
}

impl TrackQuiz for Fake {
    fn sheet<'a>(
        &'a self,
        _handle: &'a Handle,
        code: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Option<QuizSheet>>> + Send + 'a>> {
        let code = code.to_string();
        Box::pin(async move {
            self.asked.lock().expect("asked").push(code.clone());
            if code == self.code {
                Ok(Some(QuizSheet {
                    questions: self.questions.clone(),
                }))
            } else {
                Ok(None)
            }
        })
    }
}

fn sheet() -> Fake {
    Fake {
        code: "SAFETY".into(),
        questions: vec![QuizAsk {
            prompt: "Which door?".into(),
            choices: vec!["Left".into(), "Right".into()],
        }],
        asked: Mutex::new(Vec::new()),
    }
}

/// The quiz is read through the port after the session, without a correct
/// index, and each e-mail is counted once. Before the end the port is not
/// asked. A session from the previous schema stays.
#[tokio::test]
async fn a_quiz_after_the_session_is_read_through_the_port_and_counted_once() -> Result<()> {
    let (handle, manager) = workspace().await?;
    let event = agenda::create(
        &manager,
        NewEvent {
            title: "Open day".into(),
            starts_at: Some("2026-10-20T09:00".into()),
            ends_at: Some("2026-10-20T17:00".into()),
            day: None,
            place: None,
            note: None,
            audience: None,
            department: None,
            team: None,
            event_type: None,
        },
    )
    .await?
    .row
    .id;
    let now = handle.now();
    let added = sessions::add(
        &manager,
        NewSession {
            id: event.clone(),
            title: "Opening remarks".into(),
            starts_at: (now - chrono::TimeDelta::hours(2)).to_rfc3339(),
            ends_at: (now - chrono::TimeDelta::hours(1)).to_rfc3339(),
            room: None,
            speakers: None,
            bios: None,
            photos: None,
            tags: None,
            quiz: Some("safety".into()),
            live: None,
        },
    )
    .await?;
    handle
        .conn()
        .query("UPDATE _schema_version:company_events SET version = 18, fingerprint = NONE;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    assert!(xlarge_module_company_events::migrate(&handle).await?);
    let kept = sessions::of_event(&handle, &event).await?;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].quiz.as_deref(), Some("SAFETY"));

    let quiz = sheet();
    let early = quiz::attend(
        &handle,
        &event,
        &added.row.id,
        "Ada",
        "ada@example.com",
        added.row.ends_at - chrono::TimeDelta::seconds(1),
        &quiz,
    )
    .await
    .expect_err("the quiz waits until the session has ended");
    assert_eq!(early.code, "company_events.quiz_after");
    assert!(quiz.asked.lock().expect("asked").is_empty());

    let counted = quiz::attend(
        &handle,
        &event,
        &added.row.id,
        "Ada",
        "Ada@Example.com",
        added.row.ends_at,
        &quiz,
    )
    .await?;
    assert!(!counted.already);
    assert_eq!(counted.total, 1);
    assert_eq!(counted.questions.len(), 1);
    assert_eq!(counted.questions[0].prompt, "Which door?");
    assert_eq!(counted.questions[0].choices, ["Left", "Right"]);
    assert_eq!(quiz.asked.lock().expect("asked").as_slice(), ["SAFETY"]);

    let again = quiz::attend(
        &handle,
        &event,
        &added.row.id,
        "Ada",
        "ada@example.com",
        now,
        &quiz,
    )
    .await?;
    assert!(again.already);
    assert_eq!(again.total, 1);

    let other = quiz::attend(
        &handle,
        &event,
        &added.row.id,
        "Can",
        "can@example.com",
        now,
        &quiz,
    )
    .await?;
    assert!(!other.already);
    assert_eq!(other.total, 2);
    assert_eq!(quiz::attendance_of(&handle, &added.row.id).await?, 2);

    let missing = quiz::attend(
        &handle,
        &event,
        &added.row.id,
        "No",
        "no@example.com",
        now,
        &Fake {
            code: "OTHER".into(),
            questions: quiz.questions.clone(),
            asked: Mutex::new(Vec::new()),
        },
    )
    .await
    .expect_err("a course with no published quiz is not counted");
    assert_eq!(missing.code, "company_events.quiz_missing");
    assert_eq!(quiz::attendance_of(&handle, &added.row.id).await?, 2);

    let plain = sessions::add(
        &manager,
        NewSession {
            id: event.clone(),
            title: "Coffee".into(),
            starts_at: (now - chrono::TimeDelta::minutes(50)).to_rfc3339(),
            ends_at: (now - chrono::TimeDelta::minutes(40)).to_rfc3339(),
            room: None,
            speakers: None,
            bios: None,
            photos: None,
            tags: None,
            quiz: None,
            live: None,
        },
    )
    .await?;
    let asked = quiz.asked.lock().expect("asked").len();
    let no_quiz = quiz::attend(
        &handle,
        &event,
        &plain.row.id,
        "Ada",
        "ada@example.com",
        now,
        &quiz,
    )
    .await
    .expect_err("a session without a course has no quiz");
    assert_eq!(no_quiz.code, "company_events.no_quiz");
    assert_eq!(quiz.asked.lock().expect("asked").len(), asked);

    let bad = quiz::attend(&handle, &event, &added.row.id, " ", "ada", now, &quiz)
        .await
        .expect_err("a name and an e-mail");
    assert_eq!(bad.code, "company_events.attendance_name");

    let raw = handle
        .conn()
        .query("DELETE event_session_attendance")
        .await
        .map_err(AppError::from)?
        .check()
        .expect_err("attendance is kept")
        .to_string();
    assert!(raw.contains("company_events.attendance_kept"), "{raw}");
    Ok(())
}
