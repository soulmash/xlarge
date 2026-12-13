//! Weighing tickets and their number series stay inside their company (spec 199).

use xlarge_module_weighbridge::model::{Deleting, Filter, NewTicket, Second};
use xlarge_module_weighbridge::tickets;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

struct World {
    _db: Db,
    handle: Handle,
    a: Ctx,
    b: Ctx,
    multi: Ctx,
}

async fn open_again(db: &Db, handle: &Handle, email: &str) -> Result<Ctx> {
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

async fn person(db: &Db, handle: &Handle, email: &str) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    open_again(db, handle, email).await
}

async fn ready() -> Result<World> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_weighbridge::migrate(&handle).await?;
    let owner = person(&db, &handle, "owner@example.com").await?;
    let owner_id = owner.principal().user.clone();
    let session = owner.principal().session.clone().expect("a session");
    identity::add_company(
        &handle,
        Some(&session),
        &owner_id,
        &["the".to_string()],
        Some("the"),
        "south",
        "South",
    )
    .await?;
    identity::set_current_company(&handle, &session, &owner_id, "the").await?;
    let multi = open_again(&db, &handle, "owner@example.com").await?;
    let a = person(&db, &handle, "a@example.com").await?;
    let b = person(&db, &handle, "b@example.com").await?;
    identity::add_company_member(&handle, "the", &a.principal().user).await?;
    identity::add_company_member(&handle, "south", &b.principal().user).await?;
    let a = open_again(&db, &handle, "a@example.com").await?;
    let b = open_again(&db, &handle, "b@example.com").await?;
    Ok(World {
        _db: db,
        handle,
        a,
        b,
        multi,
    })
}

fn ticket(plate: &str) -> NewTicket {
    NewTicket {
        plate: plate.into(),
        partner: None,
        product: None,
        direction: None,
        unit: None,
        first: 14_250,
        second: None,
        note: None,
    }
}

#[tokio::test]
async fn identical_plates_and_numbers_stay_separate() -> Result<()> {
    let world = ready().await?;
    let a = tickets::create(&world.a, ticket("34 ABC 123")).await?;
    let b = tickets::create(&world.b, ticket("34 abc 123")).await?;
    assert_eq!(a.row.company, "the");
    assert_eq!(b.row.company, "south");
    assert_eq!(a.row.code, b.row.code);
    assert_eq!(
        tickets::list(&world.a, Filter::default()).await?.rows.len(),
        1
    );
    assert!(tickets::row(world.a.handle(), &b.row.id).await.is_err());
    assert!(
        tickets::second(
            &world.a,
            Second {
                id: b.row.id.clone(),
                version: b.row.version,
                second: 5_120
            },
        )
        .await
        .is_err()
    );
    assert!(
        tickets::delete(
            &world.a,
            Deleting {
                id: b.row.id.clone(),
                reason: "Not ours".into()
            },
        )
        .await
        .is_err()
    );
    assert_eq!(
        tickets::row(world.multi.handle(), &b.row.id).await?.plate,
        "34ABC123"
    );

    let reading = world.a.handle().company_read();
    reading
        .conn()
        .query("UPDATE type::record('weighing', $id) SET note = 'Raw', version = version + 1")
        .bind(("id", b.row.id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let mut raw = reading
        .conn()
        .query("CREATE weighing SET company = company:south, code = 'RAW', plate = 'RAW', direction = 'in', unit = 'kg', first_g = 1000, created_by = type::record('app_user', $by)")
        .bind(("by", world.a.principal().user.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let created: Vec<serde_json::Value> = raw.take(0).map_err(AppError::from)?;
    assert!(created.is_empty());
    assert!(
        tickets::row(world.b.handle(), &b.row.id)
            .await?
            .note
            .is_none()
    );
    Ok(())
}

#[tokio::test]
async fn old_tickets_migrate_to_the_first_company() -> Result<()> {
    let world = ready().await?;
    let made = tickets::create(&world.a, ticket("OLD 1")).await?;
    world
        .handle
        .conn()
        .query("UPDATE weighing SET company = NONE, version = version + 1; REMOVE FIELD company ON weighing;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    world
        .handle
        .conn()
        .query("UPDATE _schema_version:weighbridge SET fingerprint = NONE")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    xlarge_module_weighbridge::migrate(&world.handle).await?;
    assert_eq!(
        tickets::row(world.a.handle(), &made.row.id).await?.company,
        "the"
    );
    assert!(tickets::row(world.b.handle(), &made.row.id).await.is_err());
    Ok(())
}
