//! A risk's score and band are read, and a review day rings once (spec 101,
//! decision 3). The next day set on it can ring once of its own.

use xlarge_module_qms::model::At;
use xlarge_module_qms::risks::{self, NewBands, NewRisk, NewRiskReview, Rescore};
use xlarge_module_qms::seed;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::notify;
use xlarge_platform::tenant;

struct World {
    db: Db,
    handle: Handle,
    owner: Ctx,
}

async fn ready() -> Result<World> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-09-30T09:00:00Z").expect("an instant"));
    tenant::create(
        &db,
        tenant::NewTenant {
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
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_quality::migrate(&handle).await?;
    xlarge_module_qms::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let store = Store::in_memory();
    let grant = identity::sign_in(&handle, "owner@example.com", "a long enough password").await?;
    let owner = Ctx::open(&db, &store, "acme", &grant.token).await?;
    Ok(World { db, handle, owner })
}

fn code(err: AppError) -> String {
    err.code
}

async fn abouts(handle: &Handle) -> Result<Vec<String>> {
    let mut response = handle
        .conn()
        .query("SELECT VALUE about FROM notification WHERE rule = 'qms.risk_review'")
        .await
        .map_err(AppError::from)?;
    let mut found: Vec<String> = response.take(0).map_err(AppError::from)?;
    found.sort();
    Ok(found)
}

/// The score is the product, the band follows the thresholds, and each review
/// day rings once.
#[tokio::test]
async fn a_risks_score_and_band_are_read_and_its_review_day_rings_once() -> Result<()> {
    let world = ready().await?;
    let due = risks::add(
        &world.owner,
        NewRisk {
            title: "The scale drifts".into(),
            kind: "risk".into(),
            likelihood: 2,
            impact: 3,
            review_on: "2026-09-30".into(),
            treatment: Some("Check it each morning.".into()),
        },
    )
    .await?;
    assert_eq!(due.row.score, 6);
    assert_eq!(due.row.band, "medium");
    assert_eq!(due.row.treatment.as_deref(), Some("Check it each morning."));
    assert_eq!(
        code(
            risks::add(
                &world.owner,
                NewRisk {
                    title: "No".into(),
                    kind: "risk".into(),
                    likelihood: 0,
                    impact: 3,
                    review_on: "2026-10-01".into(),
                    treatment: None,
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.bad_score"
    );

    let set = risks::set_bands(
        &world.owner,
        NewBands {
            medium_from: 7,
            high_from: 12,
        },
    )
    .await?;
    assert_eq!(set.medium_from, 7);
    assert_eq!(set.high_from, 12);
    let lowered = risks::get(&world.owner, &due.row.id).await?;
    assert_eq!(lowered.row.score, 6);
    assert_eq!(lowered.row.band, "low");
    assert_eq!(
        code(
            risks::set_bands(
                &world.owner,
                NewBands {
                    medium_from: 10,
                    high_from: 10,
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.bad_bands"
    );

    let rescored = risks::rescore(
        &world.owner,
        Rescore {
            id: due.row.id.clone(),
            version: lowered.row.version,
            likelihood: 3,
            impact: 3,
        },
    )
    .await?;
    assert_eq!(rescored.row.likelihood, 3);
    assert_eq!(rescored.row.score, 9);
    assert_eq!(rescored.row.band, "medium");

    let later = risks::add(
        &world.owner,
        NewRisk {
            title: "A new method".into(),
            kind: "opportunity".into(),
            likelihood: 5,
            impact: 3,
            review_on: "2026-12-01".into(),
            treatment: None,
        },
    )
    .await?;
    assert_eq!(later.row.kind, "opportunity");
    assert_eq!(later.row.score, 15);
    assert_eq!(later.row.band, "high");

    seed(&world.handle).await?;
    xlarge_platform::entitlement::grant(&world.db, "acme", "qms", None, None).await?;
    let machine = Ctx::system(&world.db, &Store::in_memory(), "acme").await?;
    let first = notify::evaluate(&machine).await?;
    assert_eq!(first.broken, 0);
    assert_eq!(first.raised, 1);
    let second = notify::evaluate(&machine).await?;
    assert_eq!(second.raised, 0);
    assert_eq!(second.already_known, 1);
    let once = abouts(&world.handle).await?;
    assert_eq!(once.len(), 1);
    assert!(once[0].ends_with(":2026-09-30"));

    let reviewed = risks::review(
        &world.owner,
        NewRiskReview {
            id: rescored.row.id.clone(),
            version: rescored.row.version,
            note: "Still drifting. Look again tomorrow's eve.".into(),
            next_on: "2026-09-29".into(),
        },
    )
    .await?;
    assert_eq!(reviewed.row.review_on, "2026-09-29");
    assert_eq!(reviewed.reviews.len(), 1);
    assert_eq!(reviewed.reviews[0].reviewed_on, "2026-09-30");
    let third = notify::evaluate(&machine).await?;
    assert_eq!(third.raised, 1);
    let fourth = notify::evaluate(&machine).await?;
    assert_eq!(fourth.raised, 0);
    let twice = abouts(&world.handle).await?;
    assert_eq!(twice.len(), 2);
    assert!(twice.iter().any(|about| about.ends_with(":2026-09-29")));

    let closed = risks::close(
        &world.owner,
        At {
            id: reviewed.row.id.clone(),
            version: reviewed.row.version,
        },
    )
    .await?;
    assert!(!closed.open);
    let fifth = notify::evaluate(&machine).await?;
    assert_eq!(fifth.raised, 0);
    assert_eq!(abouts(&world.handle).await?.len(), 2);

    let mut bells = world
        .handle
        .conn()
        .query("SELECT role, user FROM notification WHERE rule = 'qms.risk_review'")
        .await
        .map_err(AppError::from)?;
    let rows: Vec<serde_json::Value> = bells.take(0).map_err(AppError::from)?;
    assert!(rows.iter().all(|row| row["role"] == "manager"));
    assert!(rows.iter().all(|row| row["user"].is_null()));
    Ok(())
}
