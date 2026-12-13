//! Who is here (spec 178): online, away after five quiet minutes, gone on
//! leaving. Nothing is stored. The clock is the one the test hands in.

use chrono::{DateTime, TimeDelta, Utc};
use tokio::sync::broadcast::error::TryRecvError;

use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::presence::{self, Notice};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant::{self, NewTenant};

fn at(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .expect("an instant")
        .with_timezone(&Utc)
}

fn heard(rx: &mut tokio::sync::broadcast::Receiver<Notice>, person: &str) -> Notice {
    for _ in 0..64 {
        match rx.try_recv() {
            Ok(notice) if notice.person == person => return notice,
            Ok(_) => continue,
            Err(TryRecvError::Empty | TryRecvError::Lagged(_)) => {
                panic!("no notice for {person}")
            }
            Err(TryRecvError::Closed) => panic!("the bus closed"),
        }
    }
    panic!("no notice for {person}")
}

#[test]
fn a_beat_is_heard_and_five_quiet_minutes_is_away_and_nothing_is_stored() {
    let schema = include_str!("../schema/tenant.surql");
    assert!(!schema.contains("presence"), "presence is not a table");
    let tenant = format!("t{}", xlarge_platform::ids::new_id());
    let person = format!("p{}", xlarge_platform::ids::new_id());
    let other = format!("o{}", xlarge_platform::ids::new_id());
    let start = at("2026-10-14T05:00:00Z");
    let mut bus = presence::listen();
    assert_eq!(presence::state(&tenant, &person, start), presence::OFFLINE);

    presence::beat(&tenant, &person, start);
    assert_eq!(presence::state(&tenant, &person, start), presence::ONLINE);
    assert_eq!(heard(&mut bus, &person).state, presence::ONLINE);
    assert_eq!(
        presence::state(&tenant, &person, start + TimeDelta::seconds(299)),
        presence::ONLINE
    );
    let away_at = start + TimeDelta::minutes(5);
    assert_eq!(presence::state(&tenant, &person, away_at), presence::AWAY);
    let here = presence::who(&tenant, away_at);
    assert_eq!(here.len(), 1, "{here:?}");
    assert_eq!(here[0].id, person);
    assert_eq!(here[0].state, presence::AWAY);
    assert!(
        presence::who(&other, away_at)
            .iter()
            .all(|row| row.id != person)
    );

    presence::leave(&tenant, &person);
    assert_eq!(
        presence::state(&tenant, &person, away_at),
        presence::OFFLINE
    );
    assert!(presence::who(&tenant, away_at).is_empty());
    assert_eq!(heard(&mut bus, &person).state, presence::OFFLINE);
    presence::leave(&tenant, &person);
}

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
    let ctx = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    Ok((db, ctx))
}

fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    registry.add(presence::definitions())?;
    Ok(registry)
}

async fn signed(db: &Db, email: &str) -> Result<(Ctx, String)> {
    let system = Ctx::system(db, &Store::in_memory(), "acme").await?;
    let user = identity::create_user(
        system.handle(),
        NewUser {
            email: email.into(),
            name: "Ada".into(),
            role: Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(system.handle(), email, "a long enough password").await?;
    let ctx = Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok((ctx, user.id))
}

fn row<'a>(body: &'a serde_json::Value, id: &str) -> Option<&'a serde_json::Value> {
    body["rows"]
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["id"] == id))
}

#[tokio::test]
async fn a_person_is_online_then_away_on_the_clock_and_leaving_drops_them() -> Result<()> {
    let (db, machine) = workspace().await?;
    let registry = registry()?;
    let refused = registry
        .call(&machine, "presence.beat", serde_json::json!({}))
        .await
        .expect_err("a machine is not a person");
    assert_eq!(refused.code, "presence.not_a_person");

    let (ada, id) = signed(&db, "ada@example.com").await?;
    let beat = registry
        .call(&ada, "presence.beat", serde_json::json!({}))
        .await?;
    assert_eq!(beat["state"], "online");
    let online = registry
        .call(&ada, "presence.who", serde_json::json!({}))
        .await?;
    assert_eq!(row(&online, &id).expect("ada")["state"], "online");

    db.set_clock(Clock::fixed("2026-10-14T05:05:00Z").expect("five minutes"));
    let away = registry
        .call(&ada, "presence.who", serde_json::json!({}))
        .await?;
    assert_eq!(row(&away, &id).expect("ada")["state"], "away");

    let left = registry
        .call(&ada, "presence.leave", serde_json::json!({}))
        .await?;
    assert_eq!(left["state"], "offline");
    let gone = registry
        .call(&ada, "presence.who", serde_json::json!({}))
        .await?;
    assert!(row(&gone, &id).is_none(), "{gone}");
    Ok(())
}
