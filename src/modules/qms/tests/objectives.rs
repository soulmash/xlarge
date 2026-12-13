//! An objective is active when it is created, and its results are read by
//! period (spec 102, decision 1).

use xlarge_module_qms::objectives::{self, NewObjective, NewResult};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

struct World {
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
    let grant = identity::sign_in(&handle, "owner@example.com", "a long enough password").await?;
    let owner = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    Ok(World { handle, owner })
}

fn code(err: AppError) -> String {
    err.code
}

fn objective(title: &str) -> NewObjective {
    NewObjective {
        title: title.into(),
        target: "Nine in ten on time".into(),
        measure: "Orders delivered by the promised day".into(),
    }
}

#[tokio::test]
async fn an_objective_is_active_when_created_and_its_results_are_read_by_period() -> Result<()> {
    let world = ready().await?;
    let made = objectives::add(&world.owner, objective("Deliveries on time")).await?;
    assert_eq!(made.row.state, "active");
    assert_eq!(made.row.target, "Nine in ten on time");
    assert_eq!(made.row.measure, "Orders delivered by the promised day");
    assert!(made.results.is_empty());

    assert_eq!(
        code(
            objectives::add(
                &world.owner,
                NewObjective {
                    title: "  ".into(),
                    target: "A target".into(),
                    measure: "A measure".into(),
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.say_title"
    );

    objectives::record(
        &world.owner,
        NewResult {
            id: made.row.id.clone(),
            period: "2026-09".into(),
            value: "92".into(),
            note: Some("September".into()),
        },
    )
    .await?;
    let read = objectives::record(
        &world.owner,
        NewResult {
            id: made.row.id.clone(),
            period: "2026-08".into(),
            value: "88".into(),
            note: None,
        },
    )
    .await?;
    assert_eq!(
        read.results
            .iter()
            .map(|result| result.period.as_str())
            .collect::<Vec<_>>(),
        vec!["2026-08", "2026-09"]
    );
    assert_eq!(read.results[0].value, "88");
    assert_eq!(read.results[1].note.as_deref(), Some("September"));

    assert_eq!(
        code(
            objectives::record(
                &world.owner,
                NewResult {
                    id: made.row.id.clone(),
                    period: "2026-09".into(),
                    value: "again".into(),
                    note: None,
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.period_recorded"
    );
    assert_eq!(
        code(
            objectives::record(
                &world.owner,
                NewResult {
                    id: made.row.id.clone(),
                    period: "2026-13".into(),
                    value: "no".into(),
                    note: None,
                },
            )
            .await
            .unwrap_err()
        ),
        "qms.bad_period"
    );
    assert_eq!(
        code(objectives::get(&world.owner, "missing").await.unwrap_err()),
        "qms.no_such_objective"
    );

    let listed = objectives::list(&world.handle).await?;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].state, "active");
    Ok(())
}
