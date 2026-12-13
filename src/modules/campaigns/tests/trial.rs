//! A subject trial (gap B35). Two subjects go to a sample. After the wait,
//! on the workspace clock, the subject that was opened more goes to the rest.
//! A tie keeps the original. A second open of the same mail counts once.

use xlarge_module_campaigns::model::{Adding, NewCampaign, Scheduling, SettingsChange, TrialStart};
use xlarge_module_campaigns::{sending, trial};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::outgoing::Limits;

async fn workspace(db: &Db) -> Result<Handle> {
    xlarge_platform::tenant::create(
        db,
        xlarge_platform::tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["campaigns", "partners", "crm"] {
        xlarge_platform::entitlement::grant(db, "acme", module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_crm::migrate(&handle).await?;
    xlarge_module_crm::seed(&handle).await?;
    xlarge_module_campaigns::migrate(&handle).await?;
    Ok(handle)
}

async fn owner(db: &Db, handle: &Handle) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: "olga@example.com".into(),
            name: "Olga".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(handle, "olga@example.com", "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

async fn at(db: &Db, instant: &str) -> Result<Ctx> {
    let later = db
        .clone()
        .with_clock(Clock::fixed(instant).expect("an instant"));
    let handle = later.tenant(&TenantId::parse("acme")?).await?;
    let grant = identity::sign_in(&handle, "olga@example.com", "a long enough password").await?;
    Ctx::open(&later, &Store::in_memory(), "acme", &grant.token).await
}

fn refused(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

async fn consented(owner: &Ctx, addresses: &[&str]) -> Result<()> {
    for address in addresses {
        sending::record_consent(
            owner,
            xlarge_module_campaigns::model::Consenting {
                address: (*address).into(),
                partner: None,
                given_on: "2026-10-01".into(),
                how: "Ticked on the order form".into(),
            },
        )
        .await?;
    }
    Ok(())
}

async fn drafted(owner: &Ctx, addresses: &str) -> Result<(String, i64)> {
    let made = sending::create(
        owner,
        NewCampaign {
            title: "Autumn".into(),
            subject: "Subject A".into(),
            body: "Dear customer.".into(),
            cost: None,
            purpose: "Customer campaign".into(),
            retention_until: "2027-01-01T00:00".into(),
        },
    )
    .await?;
    let added = sending::add_recipients(
        owner,
        Adding {
            id: made.row.id.clone(),
            kind: None,
            city: None,
            addresses: Some(addresses.into()),
            list: None,
            segment: None,
        },
    )
    .await?;
    Ok((made.row.id, added.row.version))
}

async fn subjects(handle: &Handle) -> Result<Vec<(String, String)>> {
    let mut found = handle
        .conn()
        .query("SELECT address, subject FROM mail WHERE kind = 'campaign' ORDER BY address")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let rows: Vec<serde_json::Value> = found
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            (
                row["address"].as_str().unwrap_or("").to_string(),
                row["subject"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect())
}

async fn variant_of(handle: &Handle, campaign: &str, variant: &str) -> Result<String> {
    let mut found = handle
        .conn()
        .query(
            "SELECT VALUE record::id(id) FROM campaign_recipient
             WHERE campaign = type::record('campaign', $id) AND variant = $variant",
        )
        .bind(("id", campaign.to_string()))
        .bind(("variant", variant.to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let ids: Vec<String> = found
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(ids.into_iter().next().unwrap_or_default())
}

#[tokio::test]
async fn the_subject_opened_more_goes_to_the_rest_after_the_wait() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-15T10:00:00Z").expect("an instant"));
    let handle = workspace(&db).await?;
    let owner = owner(&db, &handle).await?;
    consented(
        &owner,
        &[
            "a@example.com",
            "b@example.com",
            "c@example.com",
            "d@example.com",
        ],
    )
    .await?;
    let (id, version) = drafted(
        &owner,
        "a@example.com\nb@example.com\nc@example.com\nd@example.com",
    )
    .await?;
    refused(
        trial::start(
            &owner,
            TrialStart {
                id: id.clone(),
                subject_b: "Subject A".into(),
                sample: 2,
                wait_hours: 4,
            },
        )
        .await,
        "campaigns.trial.same",
    );
    refused(
        trial::start(
            &owner,
            TrialStart {
                id: id.clone(),
                subject_b: "Subject B".into(),
                sample: 1,
                wait_hours: 4,
            },
        )
        .await,
        "campaigns.trial.sample",
    );
    refused(
        trial::start(
            &owner,
            TrialStart {
                id: id.clone(),
                subject_b: "Subject B".into(),
                sample: 2,
                wait_hours: 0,
            },
        )
        .await,
        "campaigns.trial.wait",
    );
    trial::start(
        &owner,
        TrialStart {
            id: id.clone(),
            subject_b: "Subject B".into(),
            sample: 2,
            wait_hours: 4,
        },
    )
    .await?;
    refused(
        trial::start(
            &owner,
            TrialStart {
                id: id.clone(),
                subject_b: "Subject C".into(),
                sample: 2,
                wait_hours: 4,
            },
        )
        .await,
        "campaigns.trial.closed",
    );
    sending::schedule(
        &owner,
        Scheduling {
            id: id.clone(),
            version,
            send_at: "2026-10-15T09:00".into(),
        },
    )
    .await?;
    sending::set_settings(
        &owner,
        SettingsChange {
            id: None,
            version: 0,
            sending_on: true,
        },
    )
    .await?;

    let first = sending::send_due(&owner, Limits::default(), 25).await?;
    assert_eq!((first.started, first.queued, first.finished), (1, 2, 0));
    let letters = subjects(&handle).await?;
    assert_eq!(
        letters,
        vec![
            ("a@example.com".into(), "Subject A".into()),
            ("b@example.com".into(), "Subject B".into()),
        ]
    );
    let opened = variant_of(&handle, &id, "b").await?;
    assert!(trial::note_open(&owner, &opened).await?);
    assert!(!trial::note_open(&owner, &opened).await?);

    let early = at(&db, "2026-10-15T13:00:00Z").await?;
    let held = sending::send_due(&early, Limits::default(), 25).await?;
    assert_eq!((held.queued, held.finished), (0, 0));
    assert_eq!(sending::campaign(&early, &id).await?.row.state, "sending");

    let due = at(&db, "2026-10-15T14:00:00Z").await?;
    let rest = sending::send_due(&due, Limits::default(), 25).await?;
    assert_eq!((rest.queued, rest.finished), (2, 1));
    let letters = subjects(due.handle()).await?;
    assert_eq!(
        letters,
        vec![
            ("a@example.com".into(), "Subject A".into()),
            ("b@example.com".into(), "Subject B".into()),
            ("c@example.com".into(), "Subject B".into()),
            ("d@example.com".into(), "Subject B".into()),
        ]
    );
    let again = sending::send_due(&due, Limits::default(), 25).await?;
    assert_eq!(again.queued, 0);
    Ok(())
}

#[tokio::test]
async fn a_tie_keeps_the_original_subject() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-15T10:00:00Z").expect("an instant"));
    let handle = workspace(&db).await?;
    let owner = owner(&db, &handle).await?;
    consented(
        &owner,
        &[
            "a@example.com",
            "b@example.com",
            "c@example.com",
            "d@example.com",
        ],
    )
    .await?;
    let (id, version) = drafted(
        &owner,
        "a@example.com\nb@example.com\nc@example.com\nd@example.com",
    )
    .await?;
    trial::start(
        &owner,
        TrialStart {
            id: id.clone(),
            subject_b: "Subject B".into(),
            sample: 2,
            wait_hours: 4,
        },
    )
    .await?;
    sending::schedule(
        &owner,
        Scheduling {
            id: id.clone(),
            version,
            send_at: "2026-10-15T09:00".into(),
        },
    )
    .await?;
    sending::set_settings(
        &owner,
        SettingsChange {
            id: None,
            version: 0,
            sending_on: true,
        },
    )
    .await?;
    sending::send_due(&owner, Limits::default(), 25).await?;
    let due = at(&db, "2026-10-15T14:00:00Z").await?;
    let rest = sending::send_due(&due, Limits::default(), 25).await?;
    assert_eq!((rest.queued, rest.finished), (2, 1));
    let letters = subjects(due.handle()).await?;
    assert_eq!(letters[2].1, "Subject A");
    assert_eq!(letters[3].1, "Subject A");
    Ok(())
}

/// The pixel sets `opened_at`. The same open has to move the trial, or the
/// subject that people actually opened cannot win.
#[tokio::test]
async fn a_pixel_open_moves_the_trial_and_the_open_rate() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-15T10:00:00Z").expect("an instant"));
    let handle = workspace(&db).await?;
    let owner = owner(&db, &handle).await?;
    consented(
        &owner,
        &[
            "a@example.com",
            "b@example.com",
            "c@example.com",
            "d@example.com",
        ],
    )
    .await?;
    let (id, version) = drafted(
        &owner,
        "a@example.com\nb@example.com\nc@example.com\nd@example.com",
    )
    .await?;
    trial::start(
        &owner,
        TrialStart {
            id: id.clone(),
            subject_b: "Subject B".into(),
            sample: 2,
            wait_hours: 4,
        },
    )
    .await?;
    sending::schedule(
        &owner,
        Scheduling {
            id: id.clone(),
            version,
            send_at: "2026-10-15T09:00".into(),
        },
    )
    .await?;
    sending::set_settings(
        &owner,
        SettingsChange {
            id: None,
            version: 0,
            sending_on: true,
        },
    )
    .await?;
    sending::send_due(&owner, Limits::default(), 25).await?;

    let mut found = handle
        .conn()
        .query("SELECT VALUE body FROM mail WHERE kind = 'campaign' AND address = 'b@example.com'")
        .await?;
    let bodies: Vec<String> = found.take(0)?;
    let token = bodies
        .first()
        .and_then(|body| body.split("/mail/open?t=").nth(1))
        .and_then(|rest| rest.split('"').next())
        .expect("the pixel token")
        .to_string();
    assert!(sending::opened(&handle, &token).await?);
    let shown = sending::campaign(&owner, &id).await?;
    assert_eq!(shown.opened, 1);

    let mut trial = handle
        .conn()
        .query("SELECT opens_a, opens_b FROM ONLY type::record('campaign_trial', $id)")
        .bind(("id", id.clone()))
        .await?;
    let counters: Option<serde_json::Value> = trial.take(0)?;
    let counters = counters.expect("the trial");
    assert_eq!(counters["opens_a"], 0);
    assert_eq!(counters["opens_b"], 1);

    let due = at(&db, "2026-10-15T14:00:00Z").await?;
    sending::send_due(&due, Limits::default(), 25).await?;
    let letters = subjects(due.handle()).await?;
    assert_eq!(letters[2].1, "Subject B");
    assert_eq!(letters[3].1, "Subject B");
    Ok(())
}
