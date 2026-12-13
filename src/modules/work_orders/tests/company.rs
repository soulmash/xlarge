//! Work orders stay inside their company, including a raw record session (spec 199).

use xlarge_module_work_orders::jobs;
use xlarge_module_work_orders::model::{At, JobChange, JobFilter, NewJob};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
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
    xlarge_module_work_orders::migrate(&handle).await?;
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

fn new_job(title: &str, person: Option<String>) -> NewJob {
    NewJob {
        title: title.into(),
        kind: "inspection".into(),
        priority: None,
        due_on: None,
        description: None,
        person,
        people: Vec::new(),
        instrument: None,
    }
}

#[tokio::test]
async fn jobs_and_their_people_stay_inside_the_company() -> Result<()> {
    let world = ready().await?;
    let a = jobs::create(&world.a, new_job("A job", Some("a@example.com".into()))).await?;
    let b = jobs::create(&world.b, new_job("B job", Some("b@example.com".into()))).await?;
    assert_eq!(a.listed.row.company, "the");
    assert_eq!(b.listed.row.company, "south");
    assert_eq!(a.listed.row.code, b.listed.row.code);

    let a_list = jobs::list(&world.a, JobFilter::default()).await?;
    assert_eq!(a_list.rows.len(), 1);
    assert_eq!(a_list.rows[0].row.id, a.listed.row.id);
    assert!(jobs::row(world.a.handle(), &b.listed.row.id).await.is_err());
    assert!(
        jobs::list(&world.b, JobFilter::default())
            .await?
            .rows
            .iter()
            .all(|job| job.row.id == b.listed.row.id)
    );
    assert_eq!(jobs::figures(&world.a).await?.live, 1);
    assert!(
        jobs::update(
            &world.a,
            JobChange {
                id: b.listed.row.id.clone(),
                version: b.listed.row.version,
                title: Some("Stolen".into()),
                kind: None,
                priority: None,
                due_on: None,
                description: None,
                instrument: None,
            },
        )
        .await
        .is_err()
    );
    assert!(
        jobs::start(
            &world.a,
            At {
                id: b.listed.row.id.clone(),
                version: b.listed.row.version
            },
        )
        .await
        .is_err()
    );
    assert!(
        jobs::create(
            &world.a,
            new_job("Wrong person", Some("b@example.com".into()))
        )
        .await
        .is_err()
    );
    assert_eq!(
        jobs::row(world.multi.handle(), &b.listed.row.id)
            .await?
            .title,
        "B job"
    );

    let reading = world.a.handle().company_read();
    reading
        .conn()
        .query("UPDATE type::record('work_order', $id) SET title = 'Raw', version = version + 1")
        .bind(("id", b.listed.row.id.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let mut raw = reading
        .conn()
        .query("CREATE work_order SET company = company:south, code = 'RAW', title = 'Raw', kind = 'general', people = [], created_by = type::record('app_user', $by)")
        .bind(("by", world.a.principal().user.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let created: Vec<serde_json::Value> = raw.take(0).map_err(AppError::from)?;
    assert!(created.is_empty());
    assert_eq!(
        jobs::row(world.b.handle(), &b.listed.row.id).await?.title,
        "B job"
    );
    Ok(())
}

#[tokio::test]
async fn old_jobs_migrate_to_the_first_company() -> Result<()> {
    let world = ready().await?;
    let made = jobs::create(&world.a, new_job("Old", None)).await?;
    world
        .handle
        .conn()
        .query("UPDATE work_order SET company = NONE, version = version + 1; REMOVE FIELD company ON work_order;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    world
        .handle
        .conn()
        .query("UPDATE _schema_version:work_orders SET fingerprint = NONE")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    xlarge_module_work_orders::migrate(&world.handle).await?;
    assert_eq!(
        jobs::row(world.a.handle(), &made.listed.row.id)
            .await?
            .company,
        "the"
    );
    assert!(
        jobs::row(world.b.handle(), &made.listed.row.id)
            .await
            .is_err()
    );
    assert_eq!(
        jobs::people(world.a.handle(), &Page::default())
            .await?
            .rows
            .len(),
        2
    );
    Ok(())
}
