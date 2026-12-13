//! An applicant's skills (spec 178): the candidate's answer comes from the
//! employees module's skill catalogue, one level per skill.

use xlarge_module_employees::model::{NewSkill, NewSkillType};
use xlarge_module_recruitment::model::{NewApplicant, NewApplicantSkill, NewOpening};
use xlarge_module_recruitment::{hiring, skills};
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
async fn an_applicant_s_skills_come_from_the_catalogue_once_each() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;

    xlarge_module_employees::skills::save_type(
        &mia,
        NewSkillType {
            code: "CHEM".into(),
            name: "Chemical".into(),
            note: None,
        },
    )
    .await?;
    xlarge_module_employees::skills::save_skill(
        &mia,
        NewSkill {
            code: "GC".into(),
            name: "GC operation".into(),
            type_code: "CHEM".into(),
            level: Some(3),
            note: None,
        },
    )
    .await?;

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
    let applicant = hiring::add_applicant(
        &mia,
        NewApplicant {
            opening: Some(opening.row.id.clone()),
            id: None,
            name: "Grace Hopper".into(),
            email: Some("grace@example.com".into()),
            phone: None,
            notes: None,
            cv: None,
        },
    )
    .await?;

    skills::set(
        &mia,
        NewApplicantSkill {
            applicant: None,
            id: Some(applicant.row.id.clone()),
            version: None,
            skill: Some("GC".into()),
            skill_code: None,
            level: 4,
            note: Some("Five years".into()),
        },
    )
    .await?;
    skills::set(
        &mia,
        NewApplicantSkill {
            applicant: None,
            id: Some(applicant.row.id.clone()),
            version: None,
            skill: Some("GC".into()),
            skill_code: None,
            level: 5,
            note: None,
        },
    )
    .await?;
    let rows = skills::of(&handle, &applicant.row.id).await?;
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].skill_code.as_str(), rows[0].level), ("GC", 5));

    let missing = skills::set(
        &mia,
        NewApplicantSkill {
            applicant: None,
            id: Some(applicant.row.id.clone()),
            version: None,
            skill: Some("NOPE".into()),
            skill_code: None,
            level: 2,
            note: None,
        },
    )
    .await;
    assert_eq!(
        missing.expect_err("no such skill").code,
        "recruitment.no_such_skill"
    );
    Ok(())
}
