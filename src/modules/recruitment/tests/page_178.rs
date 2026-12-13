//! Applicants past the first five hundred of an opening, and the talent pool
//! past one page (spec 119, the review's small item on those two lists).

use std::collections::BTreeSet;

use xlarge_module_recruitment::model::NewOpening;
use xlarge_module_recruitment::{depth, hiring};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
use xlarge_platform::tenant;

async fn workspace(db: &Db, key: &str) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["recruitment", "employees", "departments"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_employees::seed(&handle).await?;
    xlarge_module_recruitment::migrate(&handle).await?;
    xlarge_module_recruitment::seed(&handle).await?;
    Ok(handle)
}

async fn manager(db: &Db, handle: &Handle) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: "mia@example.com".into(),
            name: "Mia".into(),
            role: Role::Manager,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(handle, "mia@example.com", "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

#[tokio::test]
async fn an_opening_reaches_the_applicant_after_five_hundred() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = manager(&db, &handle).await?;
    let opening = hiring::create_opening(
        &mia,
        NewOpening {
            title: "Laboratory technician".into(),
            department: None,
            position: None,
            sought: 1,
            description: None,
        },
    )
    .await?;
    handle
        .conn()
        .query(
            "LET $stage = (SELECT VALUE id FROM recruitment_stage
                 WHERE kind = 'open' AND archived = false ORDER BY position LIMIT 1)[0];
             FOR $n IN 1..=501 {
                 CREATE applicant SET
                     opening = type::record('job_opening', $opening),
                     name = string::concat('Applicant ', <string> $n),
                     stage = $stage,
                     created_by = type::record('app_user', $me);
             };",
        )
        .bind(("opening", opening.row.id.clone()))
        .bind(("me", mia.actor().to_string()))
        .await?;

    let first = hiring::opening(&mia, &opening.row.id, None).await?;
    assert_eq!(first.applicants.len(), 500);
    let cursor = first
        .applicants_cursor
        .clone()
        .expect("the applicant after five hundred is on the next page");
    let second = hiring::opening(&mia, &opening.row.id, Some(&cursor)).await?;
    assert_eq!(second.applicants.len(), 1);
    assert!(second.applicants_cursor.is_none());
    let seen: BTreeSet<_> = first.applicants.iter().map(|row| row.id.clone()).collect();
    assert!(!seen.contains(&second.applicants[0].id));
    Ok(())
}

#[tokio::test]
async fn the_pool_returns_the_next_page_instead_of_every_row() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = manager(&db, &handle).await?;
    let opening = hiring::create_opening(
        &mia,
        NewOpening {
            title: "Laboratory technician".into(),
            department: None,
            position: None,
            sought: 1,
            description: None,
        },
    )
    .await?;
    handle
        .conn()
        .query(
            "LET $stage = (SELECT VALUE id FROM recruitment_stage
                 WHERE kind = 'open' AND archived = false ORDER BY position LIMIT 1)[0];
             FOR $n IN 1..=3 {
                 CREATE applicant SET
                     opening = type::record('job_opening', $opening),
                     name = string::concat('Person ', <string> $n),
                     stage = $stage,
                     created_by = type::record('app_user', $me),
                     rejected_on = '2026-11-01',
                     pool_consent_on = '2026-11-01',
                     pool_consent_how = 'Signed the pool form';
             };",
        )
        .bind(("opening", opening.row.id.clone()))
        .bind(("me", mia.actor().to_string()))
        .await?;

    let asked = Page {
        cursor: None,
        limit: Some(2),
        query: None,
    };
    let first = depth::pool(&mia, &asked).await?;
    assert_eq!(first.rows.len(), 2);
    let cursor = first
        .next_cursor
        .clone()
        .expect("the third consented refusal is on the next page");
    let second = depth::pool(
        &mia,
        &Page {
            cursor: Some(cursor),
            limit: Some(2),
            query: None,
        },
    )
    .await?;
    assert_eq!(second.rows.len(), 1);
    assert!(second.next_cursor.is_none());
    assert_eq!(second.rows[0].name, "Person 3");
    Ok(())
}
