//! The hard entry gate of phase 3, tried from every side.
//!
//! Phase 3 opens only with these green: a result is entered against an
//! instrument only while its calibration is current on the workspace's day.

use serde_json::json;
use xlarge_module_calibration::actions;
use xlarge_module_calibration::model::{NewProgramme, NewReading};
use xlarge_module_calibration::published::{self, Instrument, Lock, Programme};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::page::Page;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_equipment::migrate(&handle).await?;
    xlarge_module_calibration::migrate(&handle).await?;
    Ok(handle)
}

fn from<T: serde::de::DeserializeOwned>(payload: serde_json::Value) -> T {
    serde_json::from_value(payload).expect("a payload a client could have sent")
}

async fn instrument(handle: &Handle, code: &str, parent: Option<&str>) -> Result<String> {
    Ok(xlarge_module_equipment::actions::create(
        handle,
        from(json!({"code": code, "name": code, "parent": parent})),
    )
    .await?
    .id)
}

async fn enrol(handle: &Handle, code: &str) -> Result<String> {
    Ok(actions::enrol(
        handle,
        "system",
        from::<NewProgramme>(json!({"equipment": code, "intervalDays": 365})),
    )
    .await?
    .id)
}

/// A reading, recorded on `today` (the day the lab typed it in).
async fn reading(
    handle: &Handle,
    code: &str,
    calibrated: &str,
    due: &str,
    outcome: &str,
    today: &str,
) -> Result<serde_json::Value> {
    actions::record(
        handle,
        "system",
        today,
        from::<NewReading>(json!({"equipment": code, "calibratedOn": calibrated,
                                  "dueOn": due, "outcome": outcome})),
    )
    .await
}

async fn lock(handle: &Handle, code: &str, on_day: &str) -> Result<Lock> {
    actions::lock_status(handle, code, on_day).await
}

fn code_of(lock: &Lock) -> Option<&str> {
    match lock {
        Lock::Denied { code, .. } => Some(code.as_str()),
        _ => None,
    }
}

#[tokio::test]
async fn certificate_numbers_and_notes_have_bounds() -> Result<()> {
    let handle = ready().await?;
    instrument(&handle, "BAL-1", None).await?;
    let too_long = "x".repeat(2001);
    let err = actions::enrol(
        &handle,
        "system",
        from(json!({"equipment": "BAL-1", "intervalDays": 365, "note": too_long})),
    )
    .await
    .expect_err("an unbounded programme note");
    assert!(err.code.starts_with("db."), "{err:?}");
    enrol(&handle, "BAL-1").await?;
    let err = actions::record(
        &handle,
        "system",
        "2026-09-18",
        from(json!({"equipment": "BAL-1", "calibratedOn": "2026-09-18",
                    "dueOn": "2027-09-18", "outcome": "pass",
                    "certificateNo": "x".repeat(201)})),
    )
    .await
    .expect_err("an unbounded certificate number");
    assert!(err.code.starts_with("db."), "{err:?}");
    Ok(())
}

// invariant 812
#[tokio::test]
async fn a_calibration_that_is_missing_blocks_exactly_like_one_that_is_overdue() -> Result<()> {
    let handle = ready().await?;
    instrument(&handle, "BAL-1", None).await?;
    instrument(&handle, "BAL-2", None).await?;
    enrol(&handle, "BAL-1").await?;
    enrol(&handle, "BAL-2").await?;
    reading(
        &handle,
        "BAL-2",
        "2025-01-01",
        "2026-01-01",
        "pass",
        "2025-01-01",
    )
    .await?;

    let missing = lock(&handle, "BAL-1", "2026-09-18").await?;
    let overdue = lock(&handle, "BAL-2", "2026-09-18").await?;
    let unknown = lock(&handle, "NOPE", "2026-09-18").await?;
    assert_eq!(code_of(&missing), Some("calibration.missing"));
    assert_eq!(code_of(&overdue), Some("calibration.overdue"));
    assert_eq!(code_of(&unknown), Some("calibration.no_such_equipment"));
    for answer in [&missing, &overdue, &unknown] {
        assert!(!answer.permits(), "{answer:?} let a measurement through");
    }
    Ok(())
}

// invariant 812
#[tokio::test]
async fn a_calibration_still_labelled_valid_but_past_its_date_blocks() -> Result<()> {
    let handle = ready().await?;
    instrument(&handle, "BAL-1", None).await?;
    let programme = enrol(&handle, "BAL-1").await?;
    reading(
        &handle,
        "BAL-1",
        "2025-09-17",
        "2026-09-17",
        "pass",
        "2025-09-17",
    )
    .await?;
    // There is no stored "valid" to go stale: the only label is `active`, and
    // a state the schema does not know is refused.
    let refused = handle
        .guarded(format!(
            "UPDATE calibration:`{programme}` SET state = 'valid', version += 1"
        ))
        .run()
        .await
        .map(|_| ())
        .expect_err("a stored 'valid'");
    assert!(refused.code.starts_with("db."), "{refused:?}");
    let answer = lock(&handle, "BAL-1", "2026-09-18").await?;
    assert_eq!(code_of(&answer), Some("calibration.overdue"));
    match answer {
        Lock::Denied { due_on, .. } => assert_eq!(due_on.as_deref(), Some("2026-09-17")),
        other => panic!("{other:?}"),
    }
    Ok(())
}

// invariant 812
#[tokio::test]
async fn a_current_calibration_is_allowed_and_its_identity_comes_back_to_be_recorded() -> Result<()>
{
    let handle = ready().await?;
    instrument(&handle, "BAL-1", None).await?;
    let programme = enrol(&handle, "BAL-1").await?;
    let made = reading(
        &handle,
        "BAL-1",
        "2026-09-01",
        "2027-09-01",
        "pass",
        "2026-09-01",
    )
    .await?;
    match lock(&handle, "BAL-1", "2026-09-18").await? {
        Lock::Allowed {
            calibration,
            record,
            revision,
            calibrated_on,
            due_on,
            on_day,
        } => {
            assert_eq!(calibration, programme);
            assert_eq!(record, made["record"].as_str().expect("an id"));
            assert_eq!(revision, 0);
            assert_eq!(calibrated_on, "2026-09-01");
            assert_eq!(due_on, "2027-09-01");
            assert_eq!(on_day, "2026-09-18");
        }
        other => panic!("{other:?}"),
    }
    Ok(())
}

// invariant 812
#[tokio::test]
async fn the_gate_reads_the_date_and_not_the_stored_state() -> Result<()> {
    let handle = ready().await?;
    instrument(&handle, "BAL-1", None).await?;
    enrol(&handle, "BAL-1").await?;
    reading(
        &handle,
        "BAL-1",
        "2026-09-01",
        "2026-09-17",
        "pass",
        "2026-09-01",
    )
    .await?;
    let before: Vec<serde_json::Value> = handle
        .conn()
        .query("SELECT * FROM calibration; SELECT * FROM calibration_record;")
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    assert!(
        lock(&handle, "BAL-1", "2026-09-17").await?.permits(),
        "the due day"
    );
    assert_eq!(
        code_of(&lock(&handle, "BAL-1", "2026-09-18").await?),
        Some("calibration.overdue"),
        "the day after"
    );
    let after: Vec<serde_json::Value> = handle
        .conn()
        .query("SELECT * FROM calibration; SELECT * FROM calibration_record;")
        .await
        .map_err(AppError::from)?
        .take(0)
        .map_err(AppError::from)?;
    assert_eq!(before, after, "nothing was advanced; the day decided");
    Ok(())
}

#[tokio::test]
async fn the_due_day_itself_is_allowed_and_the_day_after_is_not() -> Result<()> {
    let handle = ready().await?;
    instrument(&handle, "BAL-1", None).await?;
    enrol(&handle, "BAL-1").await?;
    reading(
        &handle,
        "BAL-1",
        "2027-02-28",
        "2028-02-28",
        "pass",
        "2027-02-28",
    )
    .await?;
    assert!(lock(&handle, "BAL-1", "2028-02-28").await?.permits());
    assert_eq!(
        code_of(&lock(&handle, "BAL-1", "2028-02-29").await?),
        Some("calibration.overdue"),
        "a leap day is a day"
    );
    assert_eq!(
        code_of(&lock(&handle, "BAL-1", "2027-02-27").await?),
        Some("calibration.not_yet_valid")
    );
    Ok(())
}

// invariant 812
#[tokio::test]
async fn an_instrument_once_under_calibration_never_answers_not_configured() -> Result<()> {
    let handle = ready().await?;
    instrument(&handle, "NEVER", None).await?;
    instrument(&handle, "ONCE", None).await?;
    let never = lock(&handle, "NEVER", "2026-09-18").await?;
    assert!(matches!(never, Lock::NotConfigured { .. }));
    assert!(!never.permits(), "not configured is not permission");

    let programme = enrol(&handle, "ONCE").await?;
    let now = actions::get(&handle, &programme).await?;
    actions::retire(
        &handle,
        from(json!({"id": programme, "version": now.version})),
    )
    .await?;
    assert_eq!(
        code_of(&lock(&handle, "ONCE", "2026-09-18").await?),
        Some("calibration.retired")
    );
    Ok(())
}

#[tokio::test]
async fn a_failed_newest_reading_blocks_even_though_an_older_one_is_in_date() -> Result<()> {
    let handle = ready().await?;
    instrument(&handle, "BAL-1", None).await?;
    enrol(&handle, "BAL-1").await?;
    reading(
        &handle,
        "BAL-1",
        "2026-08-01",
        "2027-08-01",
        "pass",
        "2026-08-01",
    )
    .await?;
    reading(
        &handle,
        "BAL-1",
        "2026-09-10",
        "2027-09-10",
        "fail",
        "2026-09-10",
    )
    .await?;
    assert_eq!(
        code_of(&lock(&handle, "BAL-1", "2026-09-18").await?),
        Some("calibration.failed")
    );
    Ok(())
}

/// The reading in force is the newest by the day it was calibrated, not the
/// last one typed in. An older pass certificate entered after a newer failure
/// is kept, and the instrument stays blocked.
#[tokio::test]
async fn a_reading_older_than_the_one_in_force_does_not_replace_it() -> Result<()> {
    let handle = ready().await?;
    instrument(&handle, "BAL-1", None).await?;
    let programme = enrol(&handle, "BAL-1").await?;
    reading(
        &handle,
        "BAL-1",
        "2026-09-10",
        "2027-09-10",
        "fail",
        "2026-09-10",
    )
    .await?;
    let late = reading(
        &handle,
        "BAL-1",
        "2026-08-01",
        "2027-08-01",
        "pass",
        "2026-09-12",
    )
    .await?;
    assert_eq!(late["current"], false, "an older reading was made current");
    assert_eq!(
        code_of(&lock(&handle, "BAL-1", "2026-09-18").await?),
        Some("calibration.failed")
    );
    // Kept on record all the same.
    let listed =
        actions::readings(&handle, xlarge_platform::page::Page::default(), &programme).await?;
    assert_eq!(listed.rows.len(), 2);

    // And the schema refuses the same move from any writer.
    let older = late["record"].as_str().expect("an id");
    let refused = handle
        .guarded(format!(
            "UPDATE calibration:`{programme}` SET current = calibration_record:`{older}`, version += 1"
        ))
        .run()
        .await
        .map(|_| ())
        .expect_err("an older reading made current directly");
    assert_eq!(refused.code, "calibration.older_than_current");
    Ok(())
}

// invariant 805
#[tokio::test]
async fn a_new_reading_after_an_overdue_one_makes_the_instrument_usable_again() -> Result<()> {
    let handle = ready().await?;
    instrument(&handle, "BAL-1", None).await?;
    enrol(&handle, "BAL-1").await?;
    reading(
        &handle,
        "BAL-1",
        "2025-01-01",
        "2026-01-01",
        "pass",
        "2025-01-01",
    )
    .await?;
    assert_eq!(
        code_of(&lock(&handle, "BAL-1", "2026-09-18").await?),
        Some("calibration.overdue")
    );
    let made = reading(
        &handle,
        "BAL-1",
        "2026-09-18",
        "2027-09-18",
        "pass",
        "2026-09-18",
    )
    .await?;
    match lock(&handle, "BAL-1", "2026-09-18").await? {
        Lock::Allowed { record, .. } => assert_eq!(record, made["record"].as_str().expect("id")),
        other => panic!("{other:?}"),
    }
    Ok(())
}

/// A detector is usable only while the chromatograph it is part of is. An
/// ancestor nobody enrolled does not stop it; one that is overdue does.
#[tokio::test]
async fn a_child_of_an_overdue_instrument_is_not_usable() -> Result<()> {
    let handle = ready().await?;
    instrument(&handle, "RACK", None).await?;
    instrument(&handle, "HPLC", Some("RACK")).await?;
    instrument(&handle, "UV", Some("HPLC")).await?;
    enrol(&handle, "HPLC").await?;
    enrol(&handle, "UV").await?;
    reading(
        &handle,
        "HPLC",
        "2025-01-01",
        "2026-01-01",
        "pass",
        "2025-01-01",
    )
    .await?;
    reading(
        &handle,
        "UV",
        "2026-09-01",
        "2027-09-01",
        "pass",
        "2026-09-01",
    )
    .await?;
    let answer = lock(&handle, "UV", "2026-09-18").await?;
    match &answer {
        Lock::Denied { code, parent, .. } => {
            assert_eq!(code, "calibration.parent_not_usable");
            assert_eq!(parent.as_deref(), Some("HPLC"));
        }
        other => panic!("{other:?}"),
    }
    // Recalibrate the parent, and the child is usable; RACK was never enrolled
    // and stops nothing.
    reading(
        &handle,
        "HPLC",
        "2026-09-18",
        "2027-09-18",
        "pass",
        "2026-09-18",
    )
    .await?;
    assert!(lock(&handle, "UV", "2026-09-18").await?.permits());
    Ok(())
}

/// Every answer the judgement gives, as a table phase 3's own event must also
/// pass. The rows are the cases; `judge` is the one reading of them.
struct Case {
    name: &'static str,
    archived: bool,
    state: Option<&'static str>,
    outcome: Option<&'static str>,
    calibrated_on: &'static str,
    due_on: &'static str,
    on_day: &'static str,
    denied: Option<&'static str>,
}

const CASES: [Case; 8] = [
    Case {
        name: "in date",
        archived: false,
        state: Some("active"),
        outcome: Some("pass"),
        calibrated_on: "2026-01-01",
        due_on: "2027-01-01",
        on_day: "2026-09-18",
        denied: None,
    },
    Case {
        name: "the due day",
        archived: false,
        state: Some("active"),
        outcome: Some("pass"),
        calibrated_on: "2026-01-01",
        due_on: "2026-09-18",
        on_day: "2026-09-18",
        denied: None,
    },
    Case {
        name: "overdue",
        archived: false,
        state: Some("active"),
        outcome: Some("pass"),
        calibrated_on: "2025-01-01",
        due_on: "2026-09-17",
        on_day: "2026-09-18",
        denied: Some("calibration.overdue"),
    },
    Case {
        name: "failed",
        archived: false,
        state: Some("active"),
        outcome: Some("fail"),
        calibrated_on: "2026-09-01",
        due_on: "2027-09-01",
        on_day: "2026-09-18",
        denied: Some("calibration.failed"),
    },
    Case {
        name: "not yet valid",
        archived: false,
        state: Some("active"),
        outcome: Some("pass"),
        calibrated_on: "2026-09-20",
        due_on: "2027-09-20",
        on_day: "2026-09-18",
        denied: Some("calibration.not_yet_valid"),
    },
    Case {
        name: "retired",
        archived: false,
        state: Some("retired"),
        outcome: Some("pass"),
        calibrated_on: "2026-01-01",
        due_on: "2027-01-01",
        on_day: "2026-09-18",
        denied: Some("calibration.retired"),
    },
    Case {
        name: "archived",
        archived: true,
        state: Some("active"),
        outcome: Some("pass"),
        calibrated_on: "2026-01-01",
        due_on: "2027-01-01",
        on_day: "2026-09-18",
        denied: Some("calibration.instrument_archived"),
    },
    Case {
        name: "missing",
        archived: false,
        state: Some("active"),
        outcome: None,
        calibrated_on: "",
        due_on: "",
        on_day: "2026-09-18",
        denied: Some("calibration.missing"),
    },
];

#[test]
fn the_judgement_answers_every_case_the_way_the_table_says() {
    for case in &CASES {
        let programme = Programme {
            id: "p".into(),
            state: case.state.unwrap_or("active").into(),
            record: case.outcome.map(|_| "r".to_string()),
            revision: Some(0),
            outcome: case.outcome.map(str::to_string),
            calibrated_on: case.outcome.map(|_| case.calibrated_on.to_string()),
            due_on: case.outcome.map(|_| case.due_on.to_string()),
        };
        let answer = published::judge(
            Some(&Instrument {
                archived: case.archived,
                programmes: vec![programme],
            }),
            case.on_day,
        );
        assert_eq!(code_of(&answer), case.denied, "{}", case.name);
        assert_eq!(answer.permits(), case.denied.is_none(), "{}", case.name);
    }
}

/// Phase 3's shape, proved now: a caller's own event, reading only the fields
/// calibration and equipment publish, refuses inside the caller's transaction
/// exactly where the judgement denies — and the caller's other write in the
/// same transaction goes with it. A result reads calibration and writes
/// nothing calibration reads, so the order of the two writes cannot matter.
#[tokio::test]
async fn a_caller_s_own_event_can_hold_the_lock_through_the_fields_calibration_publishes()
-> Result<()> {
    for case in CASES.iter().filter(|c| c.outcome.is_some()) {
        let handle = ready().await?;
        handle
            .conn()
            .query(
                r#"
                DEFINE TABLE probe_use SCHEMAFULL;
                DEFINE FIELD reading ON probe_use TYPE record<calibration_record>;
                DEFINE FIELD used_on ON probe_use TYPE string;
                DEFINE TABLE probe_other SCHEMAFULL;
                DEFINE FIELD note ON probe_other TYPE string;
                DEFINE EVENT probe_holds_the_lock ON TABLE probe_use WHEN $event = "CREATE" THEN {
                    LET $r = $after.reading;
                    IF $r.calibration.equipment.archived = true {
                        THROW '{"code":"calibration.instrument_archived"}' };
                    IF $r.calibration.state != 'active' {
                        THROW '{"code":"calibration.retired"}' };
                    IF $r.calibration.current != $r {
                        THROW '{"code":"calibration.superseded"}' };
                    IF $r.outcome != 'pass' {
                        THROW '{"code":"calibration.failed"}' };
                    IF $after.used_on < $r.calibrated_on {
                        THROW '{"code":"calibration.not_yet_valid"}' };
                    IF $r.due_on < $after.used_on {
                        THROW '{"code":"calibration.overdue"}' };
                };
                "#,
            )
            .await
            .map_err(AppError::from)?
            .check()
            .map_err(AppError::from)?;
        instrument(&handle, "BAL-1", None).await?;
        let programme = enrol(&handle, "BAL-1").await?;
        let made = reading(
            &handle,
            "BAL-1",
            case.calibrated_on,
            case.due_on,
            case.outcome.unwrap_or("pass"),
            case.calibrated_on.max(case.on_day),
        )
        .await?;
        if case.state == Some("retired") {
            let now = actions::get(&handle, &programme).await?;
            actions::retire(
                &handle,
                from(json!({"id": programme, "version": now.version})),
            )
            .await?;
        }
        if case.archived {
            let found = xlarge_module_equipment::published::by_code(&handle, "BAL-1")
                .await?
                .expect("there");
            let now = xlarge_module_equipment::actions::get(&handle, &found.id).await?;
            xlarge_module_equipment::actions::set_archived(
                &handle,
                from(json!({"id": found.id, "version": now.version})),
                true,
            )
            .await?;
        }
        let used = handle
            .guarded(
                "CREATE probe_other SET note = 'written with the result';
                 CREATE probe_use SET reading = type::record('calibration_record', $r), used_on = $on;",
            )
            .bind("r", made["record"].as_str().expect("an id"))
            .bind("on", case.on_day)
            .run()
            .await
            .map(|_| ());
        match (case.denied, used) {
            (None, Ok(())) => {}
            (Some(code), Err(err)) => assert_eq!(err.code, code, "{}", case.name),
            (want, got) => panic!("{}: wanted {want:?}, got {got:?}", case.name),
        }
        let others: Option<i64> = handle
            .conn()
            .query("RETURN count(SELECT id FROM probe_other)")
            .await
            .map_err(AppError::from)?
            .take(0)
            .map_err(AppError::from)?;
        assert_eq!(
            others.unwrap_or(0),
            i64::from(case.denied.is_none()),
            "{}: the caller's other write did not share the refusal",
            case.name
        );
        let lock = actions::lock_status(&handle, "BAL-1", case.on_day).await?;
        assert_eq!(
            code_of(&lock),
            case.denied,
            "{}: the lock and the event disagree",
            case.name
        );
    }
    Ok(())
}

#[test]
fn every_denial_the_lock_can_give_has_words() {
    for dictionary in [xlarge_module_calibration::EN, xlarge_module_calibration::TR] {
        let words: toml::Table = dictionary.parse().expect("a dictionary");
        for code in published::DENIALS {
            assert!(
                words
                    .get(code)
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.is_empty()),
                "{code} has no words"
            );
        }
    }
}

/// The status column was the raw word — `overdue`, `in_date` — in front of a
/// person reading Turkish. It is shown through the dictionary now, so every
/// word the list can give has text, found by asking the same function the
/// list asks about every answer the lock can give.
#[test]
fn every_status_the_list_can_show_has_words() {
    use xlarge_module_calibration::actions::status_word;
    let day = "2026-09-19".to_string();
    let mut answers = vec![
        Lock::Allowed {
            calibration: String::new(),
            record: String::new(),
            revision: 1,
            calibrated_on: day.clone(),
            due_on: day.clone(),
            on_day: day.clone(),
        },
        Lock::NotConfigured {
            on_day: day.clone(),
        },
    ];
    for code in published::DENIALS {
        answers.push(Lock::Denied {
            code: code.to_string(),
            due_on: None,
            parent: None,
            on_day: day.clone(),
        });
    }
    for dictionary in [xlarge_module_calibration::EN, xlarge_module_calibration::TR] {
        let words: toml::Table = dictionary.parse().expect("a dictionary");
        for answer in &answers {
            let code = format!("calibration.status.{}", status_word(answer));
            assert!(
                words
                    .get(&code)
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.is_empty()),
                "{code} has no words"
            );
        }
    }
}

#[tokio::test]
async fn the_list_and_donut_count_a_child_whose_parent_is_overdue() -> Result<()> {
    let handle = ready().await?;
    instrument(&handle, "HPLC", None).await?;
    instrument(&handle, "UV", Some("HPLC")).await?;
    enrol(&handle, "HPLC").await?;
    enrol(&handle, "UV").await?;
    reading(
        &handle,
        "HPLC",
        "2025-01-01",
        "2026-01-01",
        "pass",
        "2025-01-01",
    )
    .await?;
    reading(
        &handle,
        "UV",
        "2026-01-01",
        "2027-01-01",
        "pass",
        "2026-01-01",
    )
    .await?;

    let listing = actions::list(&handle, Page::default(), false, "2026-10-09").await?;
    let child = listing
        .rows
        .iter()
        .find(|row| row.equipment == "UV")
        .expect("child");
    assert_eq!(child.status, "parent_not_usable");
    let figures = actions::figures(&handle, "2026-10-09").await?;
    assert!(
        figures["byStatus"]
            .as_array()
            .expect("points")
            .contains(&json!({
                "label": "parent_not_usable", "value": 1
            }))
    );
    assert!(
        !figures["byStatus"]
            .as_array()
            .expect("points")
            .contains(&json!({
                "label": "in_date", "value": 1
            }))
    );
    Ok(())
}

/// The first screen's donut (spec 038): every instrument under control counted
/// by what the lock says of it today, in date before overdue before missing.
#[tokio::test]
async fn the_first_screen_counts_the_instruments_by_what_the_lock_says() -> Result<()> {
    let handle = ready().await?;
    let today = "2026-10-09";
    for code in ["PH-1", "PH-2", "OVEN-1", "SCALE-1"] {
        instrument(&handle, code, None).await?;
        enrol(&handle, code).await?;
    }
    reading(&handle, "PH-1", "2026-09-01", "2027-09-01", "pass", today).await?;
    reading(&handle, "PH-2", "2026-01-01", "2027-01-01", "pass", today).await?;
    reading(
        &handle,
        "OVEN-1",
        "2025-01-01",
        "2026-01-01",
        "pass",
        "2025-01-01",
    )
    .await?;
    let figures = actions::figures(&handle, today).await?;
    assert_eq!(
        figures["byStatus"],
        json!([
            { "label": "in_date", "value": 2 },
            { "label": "missing", "value": 1 },
            { "label": "overdue", "value": 1 },
        ]),
        "{figures}"
    );
    Ok(())
}
