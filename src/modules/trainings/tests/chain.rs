//! The chain for a course (spec 168): publishing a revision, assigning it,
//! finishing an attempt and recording competence each name that record. The
//! attempt's answers and score are the person's, so the entry says they were
//! given and keeps neither value. These go through the registry, because the
//! chain is written there and nowhere else.

use serde_json::json;
use xlarge_module_employees::model::{Linking, NewEmployee};
use xlarge_module_trainings::learning;
use xlarge_module_trainings::model::{NewCourse, QuestionSave};
use xlarge_platform::audit::{self, Asked};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant;

async fn workspace(db: &Db, key: &str) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["trainings", "employees", "departments"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_trainings::migrate(&handle).await?;
    xlarge_module_trainings::seed(&handle).await?;
    Ok(handle)
}

async fn signed_in(db: &Db, handle: &Handle, key: &str, email: &str, role: Role) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), key, &grant.token).await
}

fn refused(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    registry.add(xlarge_module_trainings::actions::definitions())?;
    registry.about(xlarge_module_trainings::actions::SUBJECTS)?;
    Ok(registry)
}

async fn card_for(handle: &Handle, by: &Ctx, person: &Ctx, name: &str) -> Result<String> {
    let made = xlarge_module_employees::actions::create(
        handle,
        by.actor(),
        NewEmployee {
            name: name.into(),
            phone: None,
            position: None,
            department: None,
            manager: None,
            hired_at: Some("2020-01-01".into()),
        },
    )
    .await?;
    xlarge_module_employees::actions::link_user(
        handle,
        Linking {
            id: made.id.clone(),
            version: made.version,
            user: Some(Some(person.actor().to_string())),
        },
    )
    .await?;
    Ok(made.id)
}

fn one<'a>(entries: &'a [audit::Entry], action: &str) -> &'a audit::Entry {
    entries
        .iter()
        .find(|entry| entry.action == action)
        .unwrap_or_else(|| panic!("no {action}"))
}

#[tokio::test]
async fn the_chain_names_the_attempt_and_keeps_no_answers() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Staff).await?;
    let oli = signed_in(&db, &handle, "acme", "oli@example.com", Role::Operator).await?;
    let noe = signed_in(&db, &handle, "acme", "noe@example.com", Role::Staff).await?;
    let registry = registry()?;

    let rows = learning::draft(
        &mia,
        NewCourse {
            code: "chain-1".into(),
            title: "Fire safety".into(),
            summary: None,
            training: None,
            method: None,
            iso: None,
            pass_mark: None,
        },
    )
    .await?;
    let course = rows
        .into_iter()
        .find(|one| one.code == "CHAIN-1")
        .expect("CHAIN-1");
    for n in 1..=5 {
        learning::save_question(
            &mia,
            QuestionSave {
                course: course.id.clone(),
                id: None,
                prompt: format!("Question {n}"),
                choices: "Yes\nNo".into(),
                correct: 0,
            },
        )
        .await?;
    }
    let course = learning::courses(&mia)
        .await?
        .into_iter()
        .find(|one| one.code == "CHAIN-1")
        .expect("CHAIN-1");

    // A role that lacks the permission is refused at the door, before a
    // handler, and the chain gains nothing from the refusal.
    refused(
        registry
            .call(
                &ada,
                "trainings.course_publish",
                json!({"id": course.id, "version": course.version}),
            )
            .await,
        "action.not_allowed",
    );
    refused(
        registry
            .call(
                &oli,
                "trainings.course_publish",
                json!({"id": course.id, "version": course.version}),
            )
            .await,
        "action.not_allowed",
    );
    refused(
        registry
            .call(
                &ada,
                "trainings.assign",
                json!({"course": course.id, "target": "role:staff", "dueOn": "2026-12-01"}),
            )
            .await,
        "action.not_allowed",
    );
    refused(
        registry
            .call(
                &oli,
                "trainings.assign",
                json!({"course": course.id, "target": "role:staff", "dueOn": "2026-12-01"}),
            )
            .await,
        "action.not_allowed",
    );
    refused(
        registry
            .call(
                &ada,
                "trainings.add_competence",
                json!({"employee": "missing", "title": "Forklift", "assessedOn": "2026-01-15"}),
            )
            .await,
        "action.not_allowed",
    );
    assert!(audit::all(&handle).await?.is_empty(), "a refusal wrote");

    let published = registry
        .call(
            &mia,
            "trainings.course_publish",
            json!({"id": course.id, "version": course.version}),
        )
        .await?;
    let published_course = published["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|row| row["code"] == "CHAIN-1")
        .expect("CHAIN-1");
    let revision = published_course["published"]
        .as_str()
        .expect("a revision")
        .to_string();

    let card = card_for(&handle, &mia, &ada, "Ada").await?;
    let assigned = registry
        .call(
            &mia,
            "trainings.assign",
            json!({"course": course.id, "target": format!("person:{card}"), "dueOn": "2026-12-01"}),
        )
        .await?;
    let assignment = assigned["id"].as_str().expect("an assignment").to_string();

    let started = registry
        .call(
            &ada,
            "trainings.attempt_start",
            json!({"course": course.id}),
        )
        .await?;
    let attempt = started["id"].as_str().expect("an attempt").to_string();
    // Four of five is 80, which is the mark. The fifth choice is the one the
    // chain must not keep.
    let answers = [0, 0, 0, 0, 1];
    let finished = registry
        .call(
            &ada,
            "trainings.attempt_finish",
            json!({"course": course.id, "answers": answers}),
        )
        .await?;
    assert_eq!(finished["id"], attempt);
    assert_eq!(finished["answers"], json!(answers));
    assert_eq!(finished["score"], 80);

    let _other = card_for(&handle, &mia, &noe, "Noe").await?;
    refused(
        registry
            .call(&noe, "trainings.attempt", json!({"id": attempt}))
            .await,
        "trainings.not_your_score",
    );

    let evidence = registry
        .call(
            &mia,
            "trainings.add_competence",
            json!({"employee": card, "title": "Walking the chain", "assessedOn": "2026-01-15"}),
        )
        .await?;
    let competence = evidence["id"].as_str().expect("evidence").to_string();

    let entries = audit::all(&handle).await?;
    let publish = one(&entries, "trainings.course_publish");
    assert_eq!(publish.subject_kind.as_deref(), Some("course_revision"));
    assert_eq!(publish.subject_id.as_deref(), Some(revision.as_str()));
    let before = publish.before.as_ref().expect("the revision remembered");
    assert_eq!(before["id"], revision);
    assert_eq!(before["course"], course.id);
    assert_eq!(before["number"], 1);

    let assign = one(&entries, "trainings.assign");
    assert_eq!(assign.subject_kind.as_deref(), Some("course_assignment"));
    assert_eq!(assign.subject_id.as_deref(), Some(assignment.as_str()));

    let start = one(&entries, "trainings.attempt_start");
    assert_eq!(start.subject_kind.as_deref(), Some("attempt"));
    assert_eq!(start.subject_id.as_deref(), Some(attempt.as_str()));

    let finish = one(&entries, "trainings.attempt_finish");
    assert_eq!(finish.action, "trainings.attempt_finish");
    assert_eq!(finish.actor, ada.actor());
    assert_eq!(finish.subject_kind.as_deref(), Some("attempt"));
    assert_eq!(finish.subject_id.as_deref(), Some(attempt.as_str()));
    assert_eq!(
        finish.input.as_ref().expect("input")["answers"],
        "[personal]"
    );
    let after = finish.after.as_ref().expect("after");
    assert_eq!(after["answers"], "[personal]");
    assert_eq!(after["score"], "[personal]");
    let paper = serde_json::to_string(finish).expect("the entry");
    assert!(!paper.contains("[0,0,0,0,1]"), "{paper}");
    assert!(!paper.contains("0,0,0,0,1"), "{paper}");
    for word in ["Yes", "No", "Question"] {
        assert!(!paper.contains(word), "the paper holds {word}: {paper}");
    }

    let recorded = one(&entries, "trainings.add_competence");
    assert_eq!(recorded.subject_kind.as_deref(), Some("competence_record"));
    assert_eq!(recorded.subject_id.as_deref(), Some(competence.as_str()));

    let history = audit::read_back(
        &handle,
        &Asked {
            subject_kind: Some("attempt".into()),
            subject_id: Some(attempt.clone()),
            ..Asked::default()
        },
        "UTC",
        &Page::default(),
    )
    .await?;
    let named: Vec<&str> = history.rows.iter().map(|row| row.action.as_str()).collect();
    assert!(named.contains(&"trainings.attempt_start"), "{named:?}");
    assert!(named.contains(&"trainings.attempt_finish"), "{named:?}");
    assert!(
        named
            .iter()
            .all(|action| action.starts_with("trainings.attempt"))
    );

    let verdict = audit::verify(&handle).await?;
    assert!(verdict.is_whole(), "{verdict:?}");
    Ok(())
}
