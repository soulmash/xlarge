//! Every rule this module promises (spec 127), with a test that tries to break
//! it: a visit expected, in, out, or cancelled while expected, a move from
//! any other state refused; a change of words never moving it; whom they
//! visit told without the visitor's name; the sweep on the clock; and one
//! workspace's never another's.

use xlarge_module_visitors::model::{At, Filter, NewVisit, SettingsChange, VisitChange};
use xlarge_module_visitors::reception;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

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
    xlarge_platform::entitlement::grant(db, key, "visitors", None, None).await?;
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_visitors::migrate(&handle).await?;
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

async fn at_day(db: &Db, handle: &Handle, instant: &str, email: &str) -> Result<Ctx> {
    let later = db
        .clone()
        .with_clock(Clock::fixed(instant).expect("an instant"));
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(&later, &Store::in_memory(), "acme", &grant.token).await
}

fn refused_with(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

fn a_visitor(name: &str, day: Option<&str>) -> NewVisit {
    NewVisit {
        name: name.into(),
        company: Some("Delta Labs".into()),
        purpose: Some("The audit".into()),
        host: Some("ada@example.com".into()),
        note: None,
        expected_on: day.map(str::to_string),
    }
}

fn at(id: &str, version: i64) -> At {
    At {
        id: id.into(),
        version,
    }
}

#[tokio::test]
async fn a_visitor_is_expected_checked_in_and_out_and_swept_after_the_keeping() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Operator).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Staff).await?;
    let eve = reception::expect(&mia, a_visitor("Eve Long", None)).await?;
    let ben = reception::expect(&mia, a_visitor("Ben Short", None)).await?;
    let cal = reception::expect(&mia, a_visitor("Cal Late", Some("2026-10-20"))).await?;
    assert_eq!(
        (eve.row.state.as_str(), eve.row.expected_on.as_str()),
        ("expected", "2026-10-14")
    );

    // invariant 958: no checking out before checking in.
    refused_with(
        reception::check_out(&mia, at(&eve.row.id, eve.row.version)).await,
        "visitors.not_now",
    );
    // invariant 957: in once, with the time; a second time changes nothing.
    let inside = reception::check_in(&mia, at(&eve.row.id, eve.row.version)).await?;
    assert!(inside.inside && inside.row.in_at.is_some());
    refused_with(
        reception::check_in(&mia, at(&eve.row.id, inside.row.version)).await,
        "visitors.not_now",
    );
    reception::check_in(&mia, at(&ben.row.id, ben.row.version)).await?;
    // Ada is told her visitor is here, without the name.
    let mut told = handle
        .conn()
        .query("SELECT code, params FROM notification WHERE user = $ada")
        .bind(("ada", ada.actor().to_string()))
        .await
        .map_err(AppError::from)?;
    let notices: Vec<serde_json::Value> = told.take(0).map_err(AppError::from)?;
    assert_eq!(notices.len(), 2);
    assert!(
        notices
            .iter()
            .all(|one| one["code"] == "visitors.alert.arrived" && !one.to_string().contains("Eve")),
        "{notices:?}"
    );
    // invariant 956: a cancellation only while expected.
    refused_with(
        reception::cancel(&mia, at(&eve.row.id, inside.row.version)).await,
        "visitors.not_now",
    );
    // invariant 922: a change of words never moves the state.
    let renamed = reception::update(
        &mia,
        VisitChange {
            id: eve.row.id.clone(),
            version: inside.row.version,
            name: Some("Eve Longer".into()),
            company: None,
            purpose: None,
            host: None,
            note: Some(Some("Badge 4".into())),
        },
    )
    .await?;
    assert_eq!(
        (renamed.row.name.as_str(), renamed.row.state.as_str()),
        ("Eve Longer", "in")
    );
    // Who is in the building now: Eve and Ben.
    let inside_now = reception::list(
        &mia,
        Filter {
            show: Some("inside".into()),
            ..Filter::default()
        },
    )
    .await?;
    assert_eq!(inside_now.rows.len(), 2);
    let out = reception::check_out(&mia, at(&eve.row.id, renamed.row.version)).await?;
    assert!(out.row.out_at.is_some() && out.row.state == "out");
    refused_with(
        reception::check_out(&mia, at(&eve.row.id, out.row.version)).await,
        "visitors.not_now",
    );
    let cancelled = reception::cancel(&mia, at(&cal.row.id, cal.row.version)).await?;
    assert_eq!(cancelled.row.state, "cancelled");

    // The keeping: 90 days after the day, Eve and Cal go; Ben, still in the
    // building, stays.
    assert_eq!(
        reception::sweep(&at_day(&db, &handle, "2027-01-12T09:00:00Z", "mia@example.com").await?)
            .await?,
        0
    );
    let later = at_day(&db, &handle, "2027-01-20T09:00:00Z", "mia@example.com").await?;
    assert_eq!(reception::sweep(&later).await?, 2);
    let gone = reception::visit(&mia, &eve.row.id).await?;
    assert!(gone.row.erased);
    assert_eq!(gone.row.name, "Erased");
    assert!(gone.row.company.is_none() && gone.row.note.is_none());
    assert!(!reception::visit(&mia, &ben.row.id).await?.row.erased);
    assert_eq!(reception::sweep(&later).await?, 0);
    // The keeping is the owner's, 180 days at most.
    refused_with(
        reception::set_settings(
            &mia,
            SettingsChange {
                id: None,
                version: 0,
                keep_days: 30,
            },
        )
        .await,
        "visitors.owner_sets_this",
    );
    let olga = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    refused_with(
        reception::set_settings(
            &olga,
            SettingsChange {
                id: None,
                version: 0,
                keep_days: 365,
            },
        )
        .await,
        "visitors.bad_keep_days",
    );
    Ok(())
}

#[tokio::test]
async fn one_workspace_s_visitors_are_another_s_never() -> Result<()> {
    // invariant 992: another workspace reads, checks in and lists none of
    // this one's visitors.
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Operator).await?;
    let eve = reception::expect(
        &mia,
        NewVisit {
            host: None,
            ..a_visitor("Eve Long", None)
        },
    )
    .await?;
    let other = workspace(&db, "globex").await?;
    let sam = signed_in(&db, &other, "globex", "sam@example.com", Role::Owner).await?;
    refused_with(
        reception::visit(&sam, &eve.row.id).await,
        "visitors.no_such_visit",
    );
    refused_with(
        reception::check_in(&sam, at(&eve.row.id, eve.row.version)).await,
        "visitors.no_such_visit",
    );
    assert!(
        reception::list(
            &sam,
            Filter {
                show: Some("all".into()),
                ..Filter::default()
            }
        )
        .await?
        .rows
        .is_empty()
    );
    Ok(())
}

/// The check-in commits, then tells the host. When the telling fails the
/// visit is already in, and a retry must still tell them: the notice is once
/// per visit, so a second check-in that already told the host stays refused.
#[tokio::test]
async fn a_failed_check_in_notice_is_raised_on_retry() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Operator).await?;
    let ada = signed_in(&db, &handle, "acme", "ada@example.com", Role::Staff).await?;
    let eve = reception::expect(&mia, a_visitor("Eve Long", None)).await?;
    // The check-in has committed and the notice has not been raised.
    handle
        .guarded(
            "UPDATE type::record('visit', $id) SET state = 'in',
                 in_at = time::now(), version = version + 1
             WHERE state = 'expected';",
        )
        .bind("id", eve.row.id.clone())
        .run()
        .await?;
    let retried = reception::check_in(&mia, at(&eve.row.id, eve.row.version)).await?;
    assert_eq!(retried.row.state, "in");
    let mut told = handle
        .conn()
        .query("SELECT code, params FROM notification WHERE user = $ada")
        .bind(("ada", ada.actor().to_string()))
        .await
        .map_err(AppError::from)?;
    let notices: Vec<serde_json::Value> = told.take(0).map_err(AppError::from)?;
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(
        notices[0]["code"] == "visitors.alert.arrived" && !notices[0].to_string().contains("Eve"),
        "{notices:?}"
    );
    refused_with(
        reception::check_in(&mia, at(&eve.row.id, retried.row.version)).await,
        "visitors.not_now",
    );
    Ok(())
}

/// A visit still expected, at a version that has moved, is stale. A visit
/// that has already moved on is not_now, including for the caller who still
/// holds the version from before the move.
#[tokio::test]
async fn a_check_in_at_the_old_version_says_which_fact_it_lost() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Operator).await?;
    signed_in(&db, &handle, "acme", "ada@example.com", Role::Staff).await?;
    let eve = reception::expect(&mia, a_visitor("Eve Long", None)).await?;
    let renamed = reception::update(
        &mia,
        VisitChange {
            id: eve.row.id.clone(),
            version: eve.row.version,
            name: Some("Eve Longer".into()),
            company: None,
            purpose: None,
            host: None,
            note: None,
        },
    )
    .await?;
    refused_with(
        reception::check_in(&mia, at(&eve.row.id, eve.row.version)).await,
        "visitors.stale",
    );
    let inside = reception::check_in(&mia, at(&eve.row.id, renamed.row.version)).await?;
    refused_with(
        reception::check_in(&mia, at(&eve.row.id, eve.row.version)).await,
        "visitors.not_now",
    );
    assert_eq!(inside.row.state, "in");
    Ok(())
}

/// The expect form is the only caller, and expect is already a write. A
/// reader of the list must not pull every sign-in account's name and email.
#[test]
fn the_directory_of_people_is_a_write() {
    let people = xlarge_module_visitors::actions::definitions()
        .into_iter()
        .find(|action| action.name == "visitors.people")
        .expect("visitors.people");
    assert_eq!(people.permission, "visitors.write");
}
