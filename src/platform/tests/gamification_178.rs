//! Goals, a challenge over a period, a badge once, and a leaderboard.
//! The job runs on the clock the test sets.

use serde_json::json;

use xlarge_platform::activities::{self, Schedule};
use xlarge_platform::clock::Clock;
use xlarge_platform::company;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::gamification;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::simple;
use xlarge_platform::tenant::{self, NewTenant};

async fn workspace() -> Result<(Db, Ctx)> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T05:00:00Z").expect("a clock"));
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
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    activities::ensure_types(&handle).await?;
    let ctx = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    Ok((db, ctx))
}

fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    registry.add(gamification::definitions())?;
    Ok(registry)
}

async fn person(db: &Db, email: &str, name: &str) -> Result<String> {
    let system = Ctx::system(db, &Store::in_memory(), "acme").await?;
    let user = identity::create_user(
        system.handle(),
        NewUser {
            email: email.into(),
            name: name.into(),
            role: Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    Ok(user.id)
}

async fn activity(ctx: &Ctx, assignee: &str, summary: &str) -> Result<()> {
    activities::schedule(
        ctx,
        Schedule {
            type_code: "todo".into(),
            summary: summary.into(),
            note: None,
            due_on: Some("2026-10-14".into()),
            assignee: Some(assignee.into()),
            record_table: None,
            record_id: None,
        },
    )
    .await?;
    Ok(())
}

fn row<'a>(body: &'a serde_json::Value, person: &str) -> Option<&'a serde_json::Value> {
    body["rows"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["person"] == person))
}

#[tokio::test]
async fn a_goal_scores_what_a_person_may_read_and_a_badge_is_given_once() -> Result<()> {
    let (db, owner) = workspace().await?;
    let registry = registry()?;
    let ada = person(&db, "ada@example.com", "Ada").await?;
    let bea = person(&db, "bea@example.com", "Bea").await?;

    let refused = registry
        .call(
            &owner,
            "gamification.put",
            json!({
                "goal": {
                    "name": "Wrong",
                    "model": "activity",
                    "measure": "average",
                    "whoField": "assignee",
                    "target": 1
                },
                "challenge": {
                    "name": "Wrong",
                    "starts": "2026-10-01",
                    "ends": "2026-10-31",
                    "members": [ada]
                }
            }),
        )
        .await
        .expect_err("average is not a measure");
    assert_eq!(refused.code, "gamification.bad_measure");

    let count = registry
        .call(
            &owner,
            "gamification.put",
            json!({
                "goal": {
                    "name": "Closed",
                    "model": "activity",
                    "measure": "count",
                    "whoField": "assignee",
                    "whoRecord": true,
                    "onField": "due_on",
                    "target": 1
                },
                "challenge": {
                    "name": "October",
                    "starts": "2026-10-01",
                    "ends": "2026-10-31",
                    "members": [ada, bea],
                    "badge": "Closer"
                }
            }),
        )
        .await?;
    let count_id = count["challenge"].as_str().expect("a challenge");

    let hidden = registry
        .call(
            &owner,
            "gamification.put",
            json!({
                "goal": {
                    "name": "People",
                    "model": "app_user",
                    "measure": "count",
                    "whoField": "id",
                    "target": 1
                },
                "challenge": {
                    "name": "Directory",
                    "starts": "2026-10-01",
                    "ends": "2026-10-31",
                    "members": [ada]
                }
            }),
        )
        .await?;
    let hidden_id = hidden["challenge"].as_str().expect("a challenge");

    let summed = registry
        .call(
            &owner,
            "gamification.put",
            json!({
                "goal": {
                    "name": "Opens",
                    "model": "screen_open",
                    "measure": "sum",
                    "sumField": "times",
                    "whoField": "person",
                    "target": 2
                },
                "challenge": {
                    "name": "Screens",
                    "starts": "2026-10-01",
                    "ends": "2026-10-31",
                    "members": [ada],
                    "badge": "Regular"
                }
            }),
        )
        .await?;
    let summed_id = summed["challenge"].as_str().expect("a challenge");

    // Nothing has been measured yet. That is a zero on the board, not an error,
    // and a badge is not given for zero.
    let quiet = registry
        .call(&owner, "gamification.compute", json!({}))
        .await?;
    assert_eq!(quiet["scored"], 3, "{quiet}");
    let quiet_board = registry
        .call(
            &owner,
            "gamification.board",
            json!({ "challenge": count_id }),
        )
        .await?;
    assert_eq!(row(&quiet_board, &ada).expect("ada")["value"], 0);
    assert_eq!(row(&quiet_board, &bea).expect("bea")["value"], 0);
    assert!(
        quiet_board["badges"].as_array().expect("badges").is_empty(),
        "{quiet_board}"
    );

    activity(&owner, &ada, "One").await?;
    activity(&owner, &bea, "Two").await?;
    activity(&owner, &bea, "Three").await?;
    simple::note(owner.handle(), &ada, "shell.home").await?;
    simple::note(owner.handle(), &ada, "shell.home").await?;
    simple::note(owner.handle(), &ada, "shell.home").await?;

    let scored = registry
        .call(&owner, "gamification.compute", json!({}))
        .await?;
    assert_eq!(scored["scored"], 3, "{scored}");

    let board = registry
        .call(
            &owner,
            "gamification.board",
            json!({ "challenge": count_id }),
        )
        .await?;
    let rows = board["rows"].as_array().expect("rows");
    assert_eq!(rows.len(), 2, "{board}");
    assert_eq!(rows[0]["person"], bea);
    assert_eq!(rows[0]["value"], 2);
    assert_eq!(rows[1]["person"], ada);
    assert_eq!(rows[1]["value"], 1);
    assert_eq!(board["badges"].as_array().expect("badges").len(), 2);

    let skipped = registry
        .call(
            &owner,
            "gamification.board",
            json!({ "challenge": hidden_id }),
        )
        .await?;
    assert!(
        skipped["rows"].as_array().expect("rows").is_empty(),
        "{skipped}"
    );

    let opens = registry
        .call(
            &owner,
            "gamification.board",
            json!({ "challenge": summed_id }),
        )
        .await?;
    assert_eq!(row(&opens, &ada).expect("ada")["value"], 3);
    assert_eq!(opens["badges"].as_array().expect("badges").len(), 1);

    activity(&owner, &ada, "Four").await?;
    registry
        .call(&owner, "gamification.compute", json!({}))
        .await?;
    let again = registry
        .call(
            &owner,
            "gamification.board",
            json!({ "challenge": count_id }),
        )
        .await?;
    assert_eq!(row(&again, &ada).expect("ada")["value"], 2);
    assert_eq!(again["badges"].as_array().expect("badges").len(), 2);

    db.set_clock(Clock::fixed("2026-11-02T12:00:00Z").expect("after the period"));
    activity(&owner, &bea, "Five").await?;
    simple::note(owner.handle(), &ada, "shell.home").await?;
    let frozen = registry
        .call(&owner, "gamification.compute", json!({}))
        .await?;
    assert_eq!(frozen["unchanged"], true, "{frozen}");
    let still = registry
        .call(
            &owner,
            "gamification.board",
            json!({ "challenge": count_id }),
        )
        .await?;
    assert_eq!(row(&still, &bea).expect("bea")["value"], 2);
    let opens_still = registry
        .call(
            &owner,
            "gamification.board",
            json!({ "challenge": summed_id }),
        )
        .await?;
    assert_eq!(row(&opens_still, &ada).expect("ada")["value"], 3);
    Ok(())
}

/// A decimal sum is whole kuruş, and a company-tagged model is that
/// person's companies. The other company's 1500.50 is not in the score.
#[tokio::test]
async fn a_decimal_sum_is_kurus_and_keeps_to_the_persons_company() -> Result<()> {
    let (db, owner) = workspace().await?;
    let registry = registry()?;
    let ada = person(&db, "ada@example.com", "Ada").await?;
    owner
        .handle()
        .conn()
        .query(format!(
            "DEFINE TABLE invoice SCHEMALESS {rule};
             CREATE company:subsidiary SET name = 'Subsidiary';
             CREATE invoice:home SET company = company:the, seller = $person,
                 on = '2026-10-10', amount = 1500.50dec;
             CREATE invoice:side SET company = company:subsidiary, seller = $person,
                 on = '2026-10-11', amount = 10.25dec;",
            rule = company::RULE
        ))
        .bind(("person", ada.clone()))
        .await?
        .check()?;
    identity::add_company_member(owner.handle(), "subsidiary", &ada).await?;
    let saved = registry
        .call(
            &owner,
            "gamification.put",
            json!({
                "goal": {
                    "name": "Taken",
                    "model": "invoice",
                    "measure": "sum",
                    "sumField": "amount",
                    "whoField": "seller",
                    "onField": "on",
                    "target": 1
                },
                "challenge": {
                    "name": "October",
                    "starts": "2026-10-01",
                    "ends": "2026-10-31",
                    "members": [ada]
                }
            }),
        )
        .await?;
    let challenge = saved["challenge"].as_str().expect("a challenge");
    registry
        .call(&owner, "gamification.compute", json!({}))
        .await?;
    let board = registry
        .call(
            &owner,
            "gamification.board",
            json!({ "challenge": challenge }),
        )
        .await?;
    assert_eq!(row(&board, &ada).expect("ada")["value"], 1025, "{board}");
    Ok(())
}
