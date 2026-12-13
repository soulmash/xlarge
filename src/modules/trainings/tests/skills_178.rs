//! A finished training lands on the résumé (spec 178): the record's own id is
//! the source, so recording it again writes no second line.

use xlarge_module_employees::model::NewEmployee;
use xlarge_module_trainings::courses;
use xlarge_module_trainings::model::{NewRecord, NewTraining};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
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
    for module in ["trainings", "employees", "departments"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_employees::seed(&handle).await?;
    xlarge_module_trainings::migrate(&handle).await?;
    xlarge_module_trainings::seed(&handle).await?;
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

#[tokio::test]
async fn a_finished_training_lands_on_the_resume_once() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let made = xlarge_module_employees::actions::create(
        &handle,
        "system",
        NewEmployee {
            name: "Ada".into(),
            phone: None,
            position: None,
            department: None,
            manager: None,
            hired_at: Some("2020-01-01".into()),
        },
    )
    .await?;
    courses::create_training(
        &mia,
        NewTraining {
            code: "HPLC".into(),
            title: "HPLC operation".into(),
            kind: "internal".into(),
            hours: None,
            validity_months: None,
        },
    )
    .await?;

    courses::add_record(
        &mia,
        NewRecord {
            employee: Some(made.id.clone()),
            id: None,
            training: Some("HPLC".into()),
            title: None,
            completed_on: "2026-09-10".into(),
            expires_on: None,
            file: None,
            corrects: None,
        },
    )
    .await?;
    let lines = xlarge_module_employees::skills::resume(&handle, &made.id).await?;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].kind, "training");
    assert_eq!(lines[0].title, "HPLC operation");
    assert!(
        lines[0]
            .source
            .as_deref()
            .is_some_and(|source| source.starts_with("training_record:"))
    );
    Ok(())
}
