//! An open survey (spec 178, B38): anybody answers a link without an account.
//! A question appears only after a chosen answer, a hidden answer scores
//! nothing and is not kept, forty finished answers fill a day, and a passing
//! score is a certificate that names nobody.

use std::collections::HashMap;

use xlarge_module_feedback::open::{self, NewOpen, Step};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::tenant;

const MONDAY: &str = "2026-10-12T09:00:00Z";
const TUESDAY: &str = "2026-10-13T09:00:00Z";

async fn workspace(db: &Db, key: &str) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_feedback::migrate(&handle).await?;
    Ok(handle)
}

async fn world() -> Result<(Db, Ctx)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed(MONDAY).expect("monday"));
    workspace(&db, "acme").await?;
    let ctx = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    Ok((db, ctx))
}

fn glaze() -> NewOpen {
    serde_json::from_value(serde_json::json!({
        "title": "Ölçme",
        "passScore": 15,
        "questions": [
            {"id": "q1", "text": "Do you glaze?", "kind": "choice", "options": ["yes", "no"]},
            {
                "id": "q2", "text": "Which glaze", "kind": "choice",
                "options": ["ash", "salt"], "after": "q1", "when": "yes",
                "points": 10, "correct": "ash"
            },
            {
                "id": "q3", "text": "Kiln shelf", "kind": "text",
                "after": "q2", "when": "ash", "points": 5, "correct": "cordierite"
            }
        ]
    }))
    .expect("a survey")
}

fn answers(pairs: &[(&str, &str)]) -> serde_json::Map<String, serde_json::Value> {
    pairs
        .iter()
        .map(|(id, value)| {
            (
                (*id).to_string(),
                serde_json::Value::String((*value).to_string()),
            )
        })
        .collect()
}

fn refused(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

async fn rows(handle: &Handle, query: &str) -> Result<Vec<serde_json::Value>> {
    let mut found = handle.conn().query(query).await.map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = found.take(0).map_err(AppError::from)?;
    Ok(rows)
}

#[tokio::test]
async fn a_question_appears_only_after_the_answer_it_waits_for_and_only_then_scores() {
    let (_db, ctx) = world().await.expect("a workspace");
    let made = open::create(&ctx, glaze()).await.expect("made");
    let survey = open::get(ctx.handle(), &made.id).await.expect("the survey");

    let first = open::page("en", &survey, &serde_json::Map::new(), None, None);
    assert!(first.contains("Do you glaze?"), "{first}");
    assert!(!first.contains("Which glaze"), "{first}");
    assert!(!first.contains("Kiln shelf"), "{first}");
    assert!(!first.contains("<script"), "{first}");
    assert!(!first.contains("type=\"email\""), "{first}");
    assert!(!first.contains("name=\"email\""), "{first}");
    assert!(!first.contains("name=\"name\""), "{first}");

    let more = open::submit(&ctx, &made.id, &answers(&[("q1", "yes")]))
        .await
        .expect("not finished");
    assert_eq!(more, Step::More);
    assert!(
        rows(ctx.handle(), "SELECT * FROM open_answer")
            .await
            .expect("rows")
            .is_empty()
    );

    let revealed = open::page(
        "en",
        &survey,
        &answers(&[("q1", "yes")]),
        Some(&Step::More),
        None,
    );
    assert!(revealed.contains("Which glaze"), "{revealed}");
    assert!(!revealed.contains("Kiln shelf"), "{revealed}");

    let deeper = open::submit(&ctx, &made.id, &answers(&[("q1", "yes"), ("q2", "ash")]))
        .await
        .expect("still one question");
    assert_eq!(deeper, Step::More);
    let shelf = open::page(
        "en",
        &survey,
        &answers(&[("q1", "yes"), ("q2", "ash")]),
        Some(&Step::More),
        None,
    );
    assert!(shelf.contains("Kiln shelf"), "{shelf}");

    // The branch that was not taken cannot smuggle in the later points.
    let hidden = open::submit(
        &ctx,
        &made.id,
        &answers(&[("q1", "no"), ("q2", "ash"), ("q3", "cordierite")]),
    )
    .await
    .expect("the short branch is finished");
    assert_eq!(
        hidden,
        Step::Done {
            score: 0,
            passed: false
        }
    );
    let stored = rows(
        ctx.handle(),
        "SELECT answers, score, passed FROM open_answer",
    )
    .await
    .expect("the answer");
    assert_eq!(stored.len(), 1, "{stored:?}");
    let text = stored[0].to_string();
    assert!(text.contains("no"), "{text}");
    assert!(!text.contains("ash"), "{text}");
    assert!(!text.contains("cordierite"), "{text}");
    assert!(
        text.contains("\"score\":0") || text.contains("\"score\": 0"),
        "{text}"
    );

    let wrong = open::submit(
        &ctx,
        &made.id,
        &answers(&[("q1", "yes"), ("q2", "salt"), ("q3", "cordierite")]),
    )
    .await
    .expect("salt hides the shelf");
    assert_eq!(
        wrong,
        Step::Done {
            score: 0,
            passed: false
        }
    );

    let passed = open::submit(
        &ctx,
        &made.id,
        &answers(&[("q1", "yes"), ("q2", "ash"), ("q3", "cordierite")]),
    )
    .await
    .expect("passed");
    assert_eq!(
        passed,
        Step::Done {
            score: 15,
            passed: true
        }
    );
}

#[tokio::test]
async fn a_certificate_is_only_for_a_passing_score_and_names_nobody() {
    let (_db, ctx) = world().await.expect("a workspace");
    let made = open::create(&ctx, glaze()).await.expect("made");
    let survey = open::get(ctx.handle(), &made.id).await.expect("the survey");
    let failing = open::page(
        "tr",
        &survey,
        &answers(&[("q1", "no")]),
        Some(&Step::Done {
            score: 0,
            passed: false,
        }),
        None,
    );
    assert!(failing.contains("Geçemediniz."), "{failing}");
    assert!(!failing.contains("data:application/pdf"), "{failing}");
    assert!(!failing.contains("certificate"), "{failing}");

    let step = Step::Done {
        score: 15,
        passed: true,
    };
    let passing = open::page("tr", &survey, &serde_json::Map::new(), Some(&step), None);
    assert!(passing.contains("Geçtiniz."), "{passing}");
    assert!(passing.contains("Katılım belgesini indir"), "{passing}");
    assert!(
        passing.contains("data:application/pdf;base64,"),
        "{passing}"
    );
    assert!(passing.contains("JVBER"), "the certificate is a PDF");
    assert!(!passing.contains('@'), "{passing}");

    let pdf = open::certificate("Ölçme", 15, "Geçtiniz.");
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.starts_with("%PDF-1.4"), "{text}");
    assert!(text.contains(&hex_of("Ölçme")), "{text}");
    assert!(text.contains(&hex_of("Geçtiniz.")), "{text}");
    assert!(text.contains("Score: 15"), "{text}");
    assert!(!text.contains('@'), "{text}");
    assert!(!text.contains("Ada"), "{text}");

    let german = open::page("de", &survey, &serde_json::Map::new(), None, None);
    assert!(german.contains("Antworten senden"), "{german}");
    let english = open::page("en", &survey, &serde_json::Map::new(), None, None);
    assert!(english.contains("Send the answers"), "{english}");
}

fn hex_of(text: &str) -> String {
    let mut out = String::from("FEFF");
    for unit in text.encode_utf16() {
        out.push_str(&format!("{unit:04X}"));
    }
    out
}

#[tokio::test]
async fn a_posted_name_is_not_kept_and_forty_answers_fill_the_day() {
    let (db, ctx) = world().await.expect("a workspace");
    let made = open::create(&ctx, glaze()).await.expect("made");
    let mut fields = HashMap::new();
    fields.insert("a_q1".into(), "no".into());
    fields.insert("email".into(), "ada@secret.test".into());
    fields.insert("name".into(), "Ada".into());
    fields.insert("phone".into(), "+905551112233".into());
    let shown = open::show(&ctx, &made.id, "en", Some(&fields))
        .await
        .expect("shown");
    assert_eq!(shown.status, 200);
    assert!(!shown.html.contains("ada@secret.test"), "{}", shown.html);
    assert!(!shown.html.contains("90555"), "{}", shown.html);
    let stored = rows(ctx.handle(), "SELECT * FROM open_answer")
        .await
        .expect("rows");
    let text = stored[0].to_string();
    assert!(!text.contains("secret"), "{text}");
    assert!(!text.contains("Ada"), "{text}");
    assert!(!text.contains("90555"), "{text}");
    assert!(!text.contains("email"), "{text}");

    let key = format!("{}_2026-10-12", made.id);
    ctx.handle()
        .conn()
        .query("UPSERT type::record('open_survey_day', $key) SET taken = 40")
        .bind(("key", key))
        .await
        .map_err(AppError::from)
        .expect("the counter")
        .check()
        .map_err(AppError::from)
        .expect("kept");
    let full = open::show(&ctx, &made.id, "en", Some(&fields))
        .await
        .expect("the page");
    assert_eq!(full.status, 429, "{}", full.html);
    assert!(full.html.contains("enough answers"), "{}", full.html);
    assert_eq!(
        rows(ctx.handle(), "SELECT * FROM open_answer")
            .await
            .expect("rows")
            .len(),
        1,
        "a full day keeps no further answer"
    );

    db.set_clock(Clock::fixed(TUESDAY).expect("tuesday"));
    let next = open::show(&ctx, &made.id, "en", Some(&fields))
        .await
        .expect("the next day");
    assert_eq!(next.status, 200, "{}", next.html);
    assert_eq!(
        rows(ctx.handle(), "SELECT * FROM open_answer")
            .await
            .expect("rows")
            .len(),
        2
    );
}

#[tokio::test]
async fn an_open_answer_stays_as_given_and_another_workspace_cannot_see_it() {
    let (db, ctx) = world().await.expect("a workspace");
    let made = open::create(&ctx, glaze()).await.expect("made");
    open::submit(&ctx, &made.id, &answers(&[("q1", "no")]))
        .await
        .expect("answered");
    let changed = ctx
        .handle()
        .conn()
        .query("DELETE open_answer")
        .await
        .map_err(AppError::from)
        .expect("the query");
    let err = AppError::from(changed.check().expect_err("an answer is not removed"));
    assert_eq!(err.code, "feedback.as_given");
    assert_eq!(
        rows(ctx.handle(), "SELECT * FROM open_answer")
            .await
            .expect("rows")
            .len(),
        1,
        "the answer is still there"
    );

    let other = workspace(&db, "globex").await.expect("the other workspace");
    refused(open::get(&other, &made.id).await, "feedback.no_such_open");
}

#[tokio::test]
async fn a_survey_that_cannot_be_answered_or_passed_is_refused() {
    let (_db, ctx) = world().await.expect("a workspace");
    let mut cycled = glaze();
    cycled.questions[0].after = Some("q2".into());
    cycled.questions[0].when = Some("ash".into());
    refused(open::create(&ctx, cycled).await, "feedback.open_question");

    let mut high = glaze();
    high.pass_score = 16;
    refused(open::create(&ctx, high).await, "feedback.open_pass");

    let mut kind = glaze();
    kind.questions[0].kind = "scale".into();
    refused(open::create(&ctx, kind).await, "feedback.open_question");

    refused(
        open::submit(&ctx, "missing", &answers(&[("q1", "no")])).await,
        "feedback.no_such_open",
    );
}
