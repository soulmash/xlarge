//! Every rule this module promises (spec 129), with a test that tries to break
//! it: a suggestion without a name keeps nothing of who sent it, in its row
//! or in the chain; a suggestion moves one step at a time, by a reviewer the
//! owner named, at the version read; a survey is answered once by each
//! person, eight at once from one leaving one, nothing linking an answer to
//! anybody, and its results counted only once five have answered; and one
//! workspace's never another's.

use xlarge_module_feedback::model::{
    Answering, Deciding, NewSuggestion, NewSurvey, Reviewing, SuggestionFilter,
};
use xlarge_module_feedback::{suggestions, surveys};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant;

const MONDAY: &str = "2026-10-12T09:00:00Z";
const THURSDAY: &str = "2026-10-15T09:00:00Z";
const NEXT_WEEK: &str = "2026-10-21T09:00:00Z";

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
    for module in ["feedback", "employees"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_feedback::migrate(&handle).await?;
    Ok(handle)
}

async fn person(handle: &Handle, email: &str, role: Role) -> Result<()> {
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
    Ok(())
}

async fn at(db: &Db, handle: &Handle, key: &str, instant: &str, email: &str) -> Result<Ctx> {
    let then = db
        .clone()
        .with_clock(Clock::fixed(instant).expect("an instant"));
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(&then, &Store::in_memory(), key, &grant.token).await
}

fn refused_with(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

struct World {
    db: Db,
    handle: Handle,
}

/// An owner, a manager, a reviewer-to-be and five staff.
async fn world() -> Result<World> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    person(&handle, "owner@acme.test", Role::Owner).await?;
    person(&handle, "manager@acme.test", Role::Manager).await?;
    person(&handle, "rev@acme.test", Role::Operator).await?;
    for n in 1..=6 {
        person(&handle, &format!("staff{n}@acme.test"), Role::Staff).await?;
    }
    Ok(World { db, handle })
}

impl World {
    async fn as_(&self, email: &str) -> Result<Ctx> {
        at(&self.db, &self.handle, "acme", MONDAY, email).await
    }
    async fn on(&self, instant: &str, email: &str) -> Result<Ctx> {
        at(&self.db, &self.handle, "acme", instant, email).await
    }
}

fn saying(text: &str) -> NewSuggestion {
    serde_json::from_value(serde_json::json!({ "text": text })).expect("a suggestion")
}

fn deciding(id: &str, version: i64, reason: Option<&str>) -> Deciding {
    serde_json::from_value(serde_json::json!({ "id": id, "version": version, "reason": reason }))
        .expect("a move")
}

fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    registry.add(xlarge_platform::actions::definitions())?;
    registry.add(xlarge_module_feedback::actions::definitions())?;
    Ok(registry)
}

async fn rows(handle: &Handle, query: &str) -> Result<Vec<serde_json::Value>> {
    let mut found = handle.conn().query(query).await.map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = found.take(0).map_err(AppError::from)?;
    Ok(rows)
}

// invariant 521
#[tokio::test]
async fn a_suggestion_without_a_name_keeps_nothing_of_who_sent_it() -> Result<()> {
    let world = world().await?;
    let staff = world.as_("staff1@acme.test").await?;
    let account = staff.actor().to_string();
    let answer = registry()?
        .call(
            &staff,
            "feedback.suggest_unnamed",
            serde_json::json!({ "text": "A quiet room for calls" }),
        )
        .await?;
    // The answer says only that it came.
    assert_eq!(answer, serde_json::json!({ "received": true }));

    // Its row: no writer, its day and no moment, born received.
    let kept = rows(&world.handle, "SELECT * FROM suggestion").await?;
    assert_eq!(kept.len(), 1);
    let row = kept[0].as_object().expect("a row");
    let mut fields: Vec<&str> = row.keys().map(String::as_str).collect();
    fields.sort();
    assert_eq!(fields, ["id", "received_on", "state", "text", "version"]);
    assert_eq!(row["state"], "received");
    assert_eq!(row["received_on"], "2026-10-12");
    let text = serde_json::to_string(&kept).expect("json");
    assert!(
        !text.contains(&account) && !text.contains("staff1"),
        "{text}"
    );

    // The chain: that something was sent, by nobody, with neither what nor
    // the answer.
    let entries = xlarge_platform::audit::all(&world.handle).await?;
    let sent: Vec<_> = entries
        .iter()
        .filter(|entry| entry.action == "feedback.suggest_unnamed")
        .collect();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].actor, "");
    assert_eq!(sent[0].actor_email, "");
    assert_eq!(sent[0].kind, "unnamed");
    assert!(
        sent[0].input.is_none() && sent[0].after.is_none(),
        "{:?}",
        sent[0]
    );
    assert!(sent[0].subject_id.is_none());
    let chain = serde_json::to_string(&entries).expect("json");
    assert!(
        !chain.contains("A quiet room"),
        "the words are not in the chain"
    );

    // The owner is told it came; the notice names nobody.
    let told = rows(&world.handle, "SELECT * FROM notification").await?;
    assert!(!told.is_empty());
    assert!(
        !serde_json::to_string(&told)
            .expect("json")
            .contains("staff1")
    );

    // And its sender cannot see it back: it is nobody's.
    let mine = suggestions::list(&staff, SuggestionFilter::default(), Page::default()).await?;
    assert!(mine.rows.is_empty());
    Ok(())
}

// invariant 521
// invariant 481
// invariant 488
// invariant 504
#[tokio::test]
async fn a_suggestion_moves_one_step_at_a_time_by_a_named_reviewer() -> Result<()> {
    let world = world().await?;
    let staff = world.as_("staff1@acme.test").await?;
    let owner = world.as_("owner@acme.test").await?;
    let made = suggestions::suggest(&staff, saying("Bike racks by the gate")).await?;
    assert_eq!(made.row.state, "received");
    assert_eq!(made.row.writer_email.as_deref(), Some("staff1@acme.test"));
    let id = made.row.id.clone();

    // Nobody but a reviewer moves it: not its writer, not a manager the
    // owner did not name, nor somebody about to be named.
    refused_with(
        suggestions::take_up(&staff, deciding(&id, 1, None)).await,
        "feedback.reviewers_only",
    );
    let manager = world.as_("manager@acme.test").await?;
    refused_with(
        suggestions::take_up(&manager, deciding(&id, 1, None)).await,
        "feedback.reviewers_only",
    );
    let reviewer = world.as_("rev@acme.test").await?;
    refused_with(
        suggestions::take_up(&reviewer, deciding(&id, 1, None)).await,
        "feedback.reviewers_only",
    );
    // Only the owner names a reviewer.
    let reviewing: Reviewing =
        serde_json::from_value(serde_json::json!({ "person": "rev@acme.test" })).expect("a person");
    refused_with(
        suggestions::set_reviewer(&manager, reviewing.clone()).await,
        "feedback.owner_names_reviewers",
    );
    suggestions::set_reviewer(&owner, reviewing).await?;

    // Received cannot be accepted outright, by the database itself.
    refused_with(
        suggestions::accept(&reviewer, deciding(&id, 1, None)).await,
        "feedback.not_now",
    );
    let taken =
        suggestions::take_up(&reviewer, deciding(&id, 1, Some("Asking facilities"))).await?;
    assert_eq!(taken.row.state, "under_review");
    // Who moved it, and when, read through the account.
    assert_eq!(
        taken.row.reviewed_by_email.as_deref(),
        Some("rev@acme.test")
    );
    assert_eq!(taken.row.reviewed_on.as_deref(), Some("2026-10-12"));
    // A move at the version that changed changes nothing.
    refused_with(
        suggestions::take_up(&reviewer, deciding(&id, 1, None)).await,
        "feedback.stale",
    );
    // A decline says why.
    refused_with(
        suggestions::decline(&reviewer, deciding(&id, 2, None)).await,
        "feedback.say_why",
    );
    // Accepted with no note keeps the one before.
    let accepted = suggestions::accept(&owner, deciding(&id, 2, None)).await?;
    assert_eq!(accepted.row.state, "accepted");
    assert_eq!(accepted.row.reason.as_deref(), Some("Asking facilities"));
    assert_eq!(
        accepted.row.reviewed_by_email.as_deref(),
        Some("owner@acme.test")
    );
    // Decided is the end.
    refused_with(
        suggestions::decline(&owner, deciding(&id, 3, Some("No"))).await,
        "feedback.not_now",
    );

    // Its writer is told.
    let told = rows(
        &world.handle,
        &format!(
            "SELECT VALUE code FROM notification WHERE user = '{}'",
            staff.actor()
        ),
    )
    .await?;
    assert!(
        told.iter().any(|code| code == "feedback.alert.decided"),
        "{told:?}"
    );
    Ok(())
}

/// Naming a reviewer twice at the version before the row existed changes it once.
#[tokio::test]
async fn naming_a_reviewer_refuses_a_stale_version() -> Result<()> {
    let world = world().await?;
    let owner = world.as_("owner@acme.test").await?;
    let first: Reviewing = serde_json::from_value(serde_json::json!({
        "person": "rev@acme.test",
        "version": 0
    }))
    .expect("a person");
    let named = suggestions::set_reviewer(&owner, first).await?;
    assert_eq!(named.version, 1);
    assert_eq!(named.reviewers.len(), 1);

    let stale: Reviewing = serde_json::from_value(serde_json::json!({
        "person": "manager@acme.test",
        "version": 0
    }))
    .expect("a person");
    refused_with(
        suggestions::set_reviewer(&owner, stale).await,
        "feedback.stale",
    );
    let still = suggestions::settings(&world.handle).await?;
    assert_eq!(still.version, 1);
    assert_eq!(still.reviewers.len(), 1);

    let next: Reviewing = serde_json::from_value(serde_json::json!({
        "person": "manager@acme.test",
        "version": 1
    }))
    .expect("a person");
    let both = suggestions::set_reviewer(&owner, next).await?;
    assert_eq!(both.version, 2);
    assert_eq!(both.reviewers.len(), 2);
    Ok(())
}

#[tokio::test]
async fn a_declined_suggestion_keeps_its_reason() -> Result<()> {
    let world = world().await?;
    let staff = world.as_("staff2@acme.test").await?;
    let owner = world.as_("owner@acme.test").await?;
    let made = suggestions::suggest(&staff, saying("Free parking")).await?;
    suggestions::take_up(&owner, deciding(&made.row.id, 1, None)).await?;
    let declined = suggestions::decline(
        &owner,
        deciding(&made.row.id, 2, Some("The lot is not ours")),
    )
    .await?;
    assert_eq!(declined.row.state, "declined");
    assert_eq!(declined.row.reason.as_deref(), Some("The lot is not ours"));
    Ok(())
}

// invariant 500
#[tokio::test]
async fn a_suggestion_s_words_are_as_sent_and_only_a_move_moves_it() -> Result<()> {
    let world = world().await?;
    let staff = world.as_("staff1@acme.test").await?;
    let made = suggestions::suggest(&staff, saying("A water fountain")).await?;
    let tried = world
        .handle
        .guarded(
            "UPDATE type::record('suggestion', $id) SET text = 'Something else', version = version + 1;",
        )
        .bind("id", &made.row.id)
        .run()
        .await;
    assert!(tried.is_err(), "the words are as sent");
    let now = suggestions::get(&staff, &made.row.id).await?;
    assert_eq!(now.row.text, "A water fountain");
    assert_eq!(now.row.state, "received");
    assert_eq!(now.row.version, 1);
    Ok(())
}

#[tokio::test]
async fn anybody_but_a_reviewer_sees_only_what_they_sent_with_their_name() -> Result<()> {
    let world = world().await?;
    let one = world.as_("staff1@acme.test").await?;
    let two = world.as_("staff2@acme.test").await?;
    let owner = world.as_("owner@acme.test").await?;
    let mine = suggestions::suggest(&one, saying("Mine")).await?;
    suggestions::suggest(&two, saying("Theirs")).await?;
    suggestions::suggest_unnamed(&one, saying("Nobody's")).await?;

    let seen = suggestions::list(&one, SuggestionFilter::default(), Page::default()).await?;
    assert_eq!(seen.rows.len(), 1);
    assert_eq!(seen.rows[0].row.text, "Mine");
    // Asking for all is still one's own.
    let asked: SuggestionFilter =
        serde_json::from_value(serde_json::json!({ "show": "all" })).expect("a filter");
    assert_eq!(
        suggestions::list(&one, asked, Page::default())
            .await?
            .rows
            .len(),
        1
    );
    refused_with(
        suggestions::get(&two, &mine.row.id).await,
        "feedback.no_such_suggestion",
    );

    // The owner sees all three, the unnamed one with no writer.
    let all = suggestions::list(&owner, SuggestionFilter::default(), Page::default()).await?;
    assert_eq!(all.rows.len(), 3);
    let unnamed: Vec<_> = all.rows.iter().filter(|one| one.unnamed).collect();
    assert_eq!(unnamed.len(), 1);
    assert!(unnamed[0].row.writer.is_none() && unnamed[0].row.writer_email.is_none());
    let first = suggestions::list(
        &owner,
        SuggestionFilter::default(),
        Page {
            limit: Some(1),
            ..Default::default()
        },
    )
    .await?;
    let second = suggestions::list(
        &owner,
        SuggestionFilter::default(),
        Page {
            cursor: first.next_cursor.clone(),
            limit: Some(1),
            ..Default::default()
        },
    )
    .await?;
    assert_ne!(first.rows[0].row.id, second.rows[0].row.id);
    assert!(second.next_cursor.is_some());
    Ok(())
}

fn survey(title: &str, questions: &str, opens: &str, closes: &str) -> NewSurvey {
    serde_json::from_value(serde_json::json!({
        "title": title,
        "questions": questions,
        "opensOn": opens,
        "closesOn": closes,
    }))
    .expect("a survey")
}

#[tokio::test]
async fn surveys_have_a_real_second_page() -> Result<()> {
    let world = world().await?;
    let owner = world.as_("owner@acme.test").await?;
    surveys::create(
        &owner,
        survey("One", "scale: Ok?", "2026-10-12", "2026-10-20"),
    )
    .await?;
    surveys::create(
        &owner,
        survey("Two", "scale: Ok?", "2026-10-13", "2026-10-20"),
    )
    .await?;
    let first = surveys::list(
        &owner,
        Page {
            limit: Some(1),
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(first.rows[0].row.title, "Two");
    let second = surveys::list(
        &owner,
        Page {
            cursor: first.next_cursor,
            limit: Some(1),
            ..Default::default()
        },
    )
    .await?;
    assert_eq!(second.rows[0].row.title, "One");
    assert!(second.next_cursor.is_none());
    Ok(())
}

fn answering(id: &str, answers: serde_json::Value) -> Answering {
    serde_json::from_value(serde_json::json!({ "id": id, "answers": answers })).expect("answers")
}

// turkish-on-purpose: a kind word in Turkish is what the second line tries.
const QUESTIONS: &str =
    "scale: How is the canteen?\nseçim: Team lunch on | Monday | Friday\ntext: Anything else?";

// invariant 502
// invariant 519
// invariant 552
// invariant 484
#[tokio::test]
async fn a_survey_is_made_with_its_questions_in_order_and_no_answer() -> Result<()> {
    let world = world().await?;
    let manager = world.as_("manager@acme.test").await?;
    refused_with(
        surveys::create(
            &manager,
            survey("Empty", "  \n ", "2026-10-14", "2026-10-20"),
        )
        .await,
        "feedback.no_questions",
    );
    refused_with(
        surveys::create(
            &manager,
            survey(
                "Bad",
                "choice: Only one | option",
                "2026-10-14",
                "2026-10-20",
            ),
        )
        .await,
        "feedback.choice_needs_options",
    );
    refused_with(
        surveys::create(
            &manager,
            survey("Back", QUESTIONS, "2026-10-20", "2026-10-14"),
        )
        .await,
        "feedback.closes_before_it_opens",
    );
    let made = surveys::create(
        &manager,
        survey("Autumn", QUESTIONS, "2026-10-14", "2026-10-20"),
    )
    .await?;
    let ids: Vec<&str> = made.row.questions.iter().map(|q| q.id.as_str()).collect();
    assert_eq!(ids, ["q1", "q2", "q3"]);
    let kinds: Vec<&str> = made.row.questions.iter().map(|q| q.kind.as_str()).collect();
    assert_eq!(kinds, ["scale", "choice", "text"]);
    assert_eq!(made.row.questions[1].options, ["Monday", "Friday"]);
    assert_eq!(made.row.answers, 0);
    assert_eq!(made.standing, "coming");
    assert_eq!(
        made.row.created_by_email.as_deref(),
        Some("manager@acme.test")
    );
    // The database keeps a survey of none from anybody who writes past the code.
    let tried = world
        .handle
        .guarded("CREATE survey SET title = 'x', questions = [], opens_on = '2026-10-14', closes_on = '2026-10-20', created_by = type::record('app_user', $me);")
        .bind("me", manager.actor())
        .run()
        .await;
    assert!(tried.is_err());
    Ok(())
}

/// A staff choice takes the same cap as an open question: at most eight
/// options, each at most eighty letters.
#[tokio::test]
async fn a_staff_choice_is_capped_like_an_open_question() -> Result<()> {
    let world = world().await?;
    let manager = world.as_("manager@acme.test").await?;
    let many = format!(
        "choice: Which day? | {}",
        (1..=9)
            .map(|n| format!("day{n}"))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    refused_with(
        surveys::create(&manager, survey("Many", &many, "2026-10-14", "2026-10-20")).await,
        "feedback.choice_needs_options",
    );
    let long = format!("choice: Which? | {} | other", "a".repeat(81));
    refused_with(
        surveys::create(&manager, survey("Long", &long, "2026-10-14", "2026-10-20")).await,
        "feedback.bad_question",
    );
    let fits = format!(
        "choice: Which? | {}",
        (1..=8)
            .map(|n| format!("{n:0>80}"))
            .collect::<Vec<_>>()
            .join(" | ")
    );
    let made = surveys::create(&manager, survey("Fits", &fits, "2026-10-14", "2026-10-20")).await?;
    assert_eq!(made.row.questions[0].options.len(), 8);
    assert!(
        made.row.questions[0]
            .options
            .iter()
            .all(|option| option.chars().count() == 80)
    );
    Ok(())
}

// invariant 485
// invariant 486
#[tokio::test]
async fn five_answers_are_counted_without_names_and_fewer_show_nothing() -> Result<()> {
    let world = world().await?;
    let manager = world.as_("manager@acme.test").await?;
    let made = surveys::create(
        &manager,
        survey("Autumn", QUESTIONS, "2026-10-14", "2026-10-20"),
    )
    .await?;
    let id = made.row.id.clone();
    // Not open yet.
    let early = world.as_("staff1@acme.test").await?;
    refused_with(
        surveys::answer(&early, answering(&id, serde_json::json!({ "q1": 3 }))).await,
        "feedback.not_open",
    );
    let given = [
        serde_json::json!({ "q1": 5, "q2": "Friday", "q3": "More soup" }),
        serde_json::json!({ "q1": "4", "q2": "Friday" }),
        serde_json::json!({ "q1": 4, "q2": "Monday", "q3": "" }),
        serde_json::json!({ "q1": 2, "q3": "Longer hours" }),
    ];
    for (n, answers) in given.iter().enumerate() {
        let ctx = world
            .on(THURSDAY, &format!("staff{}@acme.test", n + 1))
            .await?;
        surveys::answer(&ctx, answering(&id, answers.clone())).await?;
    }
    let manager_then = world.on(THURSDAY, "manager@acme.test").await?;
    let four = surveys::get(&manager_then, &id).await?;
    assert_eq!(four.row.answers, 4);
    assert!(
        !four.results_shown && four.results.is_empty(),
        "four are too few"
    );

    // A bad answer is refused and counts nothing.
    let fifth = world.on(THURSDAY, "staff5@acme.test").await?;
    refused_with(
        surveys::answer(&fifth, answering(&id, serde_json::json!({ "q1": 6 }))).await,
        "feedback.bad_answer",
    );
    refused_with(
        surveys::answer(
            &fifth,
            answering(&id, serde_json::json!({ "q2": "Sunday" })),
        )
        .await,
        "feedback.bad_answer",
    );
    refused_with(
        surveys::answer(&fifth, answering(&id, serde_json::json!({ "q9": 1 }))).await,
        "feedback.no_such_question",
    );
    // The form's way: the boxes beside whatever else it carries.
    let flat: Answering = serde_json::from_value(serde_json::json!({
        "id": id, "version": 1, "q1": "5", "q2": "", "q3": "Thank you"
    }))
    .expect("a form");
    surveys::answer(&fifth, flat).await?;

    let five = surveys::get(&manager_then, &id).await?;
    assert_eq!(five.row.answers, 5);
    assert!(five.results_shown);
    let scale = &five.results[0];
    assert_eq!(scale.answered, 5);
    assert_eq!(scale.mean, Some(rust_decimal::Decimal::from(4)));
    let steps: Vec<i64> = scale.counts.iter().map(|c| c.value).collect();
    assert_eq!(steps, [0, 1, 0, 2, 2]);
    let choice = &five.results[1];
    assert_eq!(choice.answered, 3);
    let picked: Vec<(&str, i64)> = choice
        .counts
        .iter()
        .map(|c| (c.label.as_str(), c.value))
        .collect();
    assert_eq!(picked, [("Monday", 1), ("Friday", 2)]);
    let text = &five.results[2];
    assert_eq!(text.texts, ["Longer hours", "More soup", "Thank you"]);
    assert_eq!(five.texts.len(), 3);

    // Staff see neither results nor surveys that are not open.
    let staff = world.on(THURSDAY, "staff6@acme.test").await?;
    let theirs = surveys::get(&staff, &id).await?;
    assert!(!theirs.results_shown && theirs.results.is_empty());
    assert!(theirs.may_answer && theirs.slots.len() == 3);
    assert_eq!(theirs.slots[0].options, ["1", "2", "3", "4", "5"]);
    let later = world.on(NEXT_WEEK, "staff6@acme.test").await?;
    refused_with(surveys::get(&later, &id).await, "feedback.no_such_survey");
    Ok(())
}

/// Puts the answer cap back however the test ends.
struct AnswerCap;

impl Drop for AnswerCap {
    fn drop(&mut self) {
        surveys::answers_limit_for_test(None);
    }
}

/// A mean from a set the read cut off is not the survey's mean.
#[tokio::test]
async fn a_mean_is_not_published_from_a_cut_set_of_answers() -> Result<()> {
    let world = world().await?;
    let manager = world.as_("manager@acme.test").await?;
    let made = surveys::create(
        &manager,
        survey("Cut", "scale: How was it?", "2026-10-12", "2026-10-20"),
    )
    .await?;
    let id = made.row.id.clone();
    for (n, score) in (1..=5).zip([1, 2, 3, 4, 5]) {
        let ctx = world.as_(&format!("staff{n}@acme.test")).await?;
        surveys::answer(&ctx, answering(&id, serde_json::json!({ "q1": score }))).await?;
    }
    surveys::answers_limit_for_test(Some(2));
    let _restore = AnswerCap;
    let cut = surveys::get(&manager, &id).await?;
    assert!(cut.results_shown);
    assert_eq!(cut.row.answers, 5);
    assert_eq!(cut.results[0].mean, None);
    drop(_restore);

    let whole = surveys::get(&manager, &id).await?;
    assert_eq!(whole.results[0].mean, Some(rust_decimal::Decimal::from(3)));
    Ok(())
}

// invariant 503
#[tokio::test]
async fn one_person_answers_once_even_eight_times_at_once() -> Result<()> {
    let world = world().await?;
    let manager = world.as_("manager@acme.test").await?;
    let made = surveys::create(
        &manager,
        survey("Quick", "scale: Good week?", "2026-10-12", "2026-10-20"),
    )
    .await?;
    let id = made.row.id.clone();
    let mut tries = Vec::new();
    for _ in 0..8 {
        let ctx = world.as_("staff1@acme.test").await?;
        let id = id.clone();
        tries.push(tokio::spawn(async move {
            surveys::answer(&ctx, answering(&id, serde_json::json!({ "q1": 4 }))).await
        }));
    }
    let mut through = 0;
    for tried in tries {
        match tried.await.expect("a task") {
            Ok(_) => through += 1,
            Err(err) => assert_eq!(err.code, "feedback.answered", "{err:?}"),
        }
    }
    assert_eq!(through, 1);
    let answers = rows(&world.handle, "SELECT * FROM survey_answer").await?;
    let marks = rows(&world.handle, "SELECT * FROM survey_answered").await?;
    assert_eq!((answers.len(), marks.len()), (1, 1));
    // A second, later, is refused too.
    let again = world.on(THURSDAY, "staff1@acme.test").await?;
    refused_with(
        surveys::answer(&again, answering(&id, serde_json::json!({ "q1": 1 }))).await,
        "feedback.answered",
    );
    assert!(surveys::get(&again, &id).await?.answered);
    Ok(())
}

#[tokio::test]
async fn nothing_in_the_database_links_an_answer_to_a_person() -> Result<()> {
    let world = world().await?;
    let manager = world.as_("manager@acme.test").await?;
    let made = surveys::create(
        &manager,
        survey("Quiet", "scale: Fair?", "2026-10-12", "2026-10-20"),
    )
    .await?;
    let mut accounts = Vec::new();
    for n in 1..=3 {
        let ctx = world.as_(&format!("staff{n}@acme.test")).await?;
        accounts.push(ctx.actor().to_string());
        registry()?
            .call(
                &ctx,
                "feedback.answer_unnamed",
                serde_json::json!({ "id": made.row.id, "answers": { "q1": n } }),
            )
            .await?;
    }
    // An answer keeps the survey and what was answered: no account, no moment.
    for answer in rows(&world.handle, "SELECT * FROM survey_answer").await? {
        let mut fields: Vec<&str> = answer
            .as_object()
            .expect("a row")
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort();
        assert_eq!(fields, ["answers", "id", "survey"]);
    }
    // The marks are digests keyed with the server's secret: not the account,
    // not its plain digest, and not in the answers' order.
    let marks = rows(
        &world.handle,
        "SELECT VALUE record::id(id) FROM survey_answered",
    )
    .await?;
    assert_eq!(marks.len(), 3);
    for account in &accounts {
        let plain = identity::digest_of(&format!("{}\0{account}", made.row.id));
        for mark in &marks {
            let mark = mark.as_str().expect("an id");
            assert!(!mark.contains(account.as_str()) && mark != plain);
        }
    }
    // Neither table, nor the chain, holds an account or an address.
    let everything = serde_json::to_string(&(
        rows(&world.handle, "SELECT * FROM survey_answer").await?,
        rows(&world.handle, "SELECT * FROM survey_answered").await?,
        xlarge_platform::audit::all(&world.handle)
            .await?
            .into_iter()
            .filter(|entry| entry.action == "feedback.answer_unnamed")
            .collect::<Vec<_>>(),
    ))
    .expect("json");
    for account in &accounts {
        assert!(!everything.contains(account.as_str()), "{everything}");
    }
    assert!(!everything.contains("staff"), "{everything}");
    // An answer is as given.
    let tried = world.handle.guarded("DELETE survey_answer;").run().await;
    assert!(tried.is_err());
    Ok(())
}

// invariant 480
// invariant 518
#[tokio::test]
async fn a_survey_closed_early_is_answered_no_more_and_never_opens_again() -> Result<()> {
    let world = world().await?;
    let manager = world.as_("manager@acme.test").await?;
    let made = surveys::create(
        &manager,
        survey("Short", "scale: Ok?", "2026-10-12", "2026-10-30"),
    )
    .await?;
    let id = made.row.id.clone();
    assert_eq!(made.standing, "open");
    let on_thursday = world.on(THURSDAY, "manager@acme.test").await?;
    refused_with(surveys::close(&on_thursday, &id, 5).await, "feedback.stale");
    let closed = surveys::close(&on_thursday, &id, 1).await?;
    assert_eq!(closed.row.closes_on, "2026-10-14");
    assert_eq!(closed.standing, "closed");
    // Answered no more, that very day.
    let staff = world.on(THURSDAY, "staff1@acme.test").await?;
    refused_with(
        surveys::answer(&staff, answering(&id, serde_json::json!({ "q1": 3 }))).await,
        "feedback.not_open",
    );
    // And no write opens it again: there is none, and its days stay.
    let later = world.on(NEXT_WEEK, "manager@acme.test").await?;
    assert_eq!(surveys::get(&later, &id).await?.standing, "closed");
    // A coming one closed never opens.
    let coming = surveys::create(
        &manager,
        survey("Later", "scale: Ok?", "2026-11-01", "2026-11-10"),
    )
    .await?;
    assert_eq!(coming.standing, "coming");
    let shut = surveys::close(&manager, &coming.row.id, 1).await?;
    assert_eq!(shut.standing, "closed");
    let november = world
        .on("2026-11-02T09:00:00Z", "manager@acme.test")
        .await?;
    assert_eq!(
        surveys::get(&november, &coming.row.id).await?.standing,
        "closed"
    );
    Ok(())
}

// invariant 531
// invariant 534
// invariant 536
#[tokio::test]
async fn one_workspace_s_suggestions_and_surveys_are_another_s_never() -> Result<()> {
    let world = world().await?;
    let other = workspace(&world.db, "other").await?;
    person(&other, "owner@other.test", Role::Owner).await?;
    let theirs = at(&world.db, &other, "other", MONDAY, "owner@other.test").await?;
    let theirs_suggestion = suggestions::suggest(&theirs, saying("Theirs")).await?;
    let theirs_survey = surveys::create(
        &theirs,
        survey("Theirs", "scale: Ok?", "2026-10-12", "2026-10-20"),
    )
    .await?;

    let owner = world.as_("owner@acme.test").await?;
    assert!(
        suggestions::list(&owner, SuggestionFilter::default(), Page::default())
            .await?
            .rows
            .is_empty()
    );
    assert!(
        surveys::list(&owner, Page::default())
            .await?
            .rows
            .is_empty()
    );
    refused_with(
        suggestions::get(&owner, &theirs_suggestion.row.id).await,
        "feedback.no_such_suggestion",
    );
    refused_with(
        surveys::get(&owner, &theirs_survey.row.id).await,
        "feedback.no_such_survey",
    );
    refused_with(
        surveys::answer(
            &owner,
            answering(&theirs_survey.row.id, serde_json::json!({ "q1": 1 })),
        )
        .await,
        "feedback.no_such_survey",
    );
    Ok(())
}
