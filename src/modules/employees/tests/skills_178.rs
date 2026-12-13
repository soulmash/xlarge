//! Skills and résumés (spec 178): skill types, skills with a level, what a
//! position needs and the gap report, a person's own skills and résumé, and
//! a finished training written on the résumé once.

use xlarge_module_employees::model::{
    NewEmployee, NewEmployeeSkill, NewPosition, NewPositionSkill, NewResumeLine, NewSkill,
    NewSkillType,
};
use xlarge_module_employees::{actions, skills};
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
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_employees::seed(&handle).await?;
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

fn a_card(name: &str, position: Option<&str>) -> NewEmployee {
    NewEmployee {
        name: name.into(),
        phone: None,
        position: position.map(str::to_string),
        department: None,
        manager: None,
        hired_at: Some("2020-01-01".into()),
    }
}

#[tokio::test]
async fn a_skill_type_a_skill_and_the_gap_between_a_position_and_its_people() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let manager = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;

    let kind = skills::save_type(
        &manager,
        NewSkillType {
            code: "CHEM".into(),
            name: "Chemical".into(),
            note: None,
        },
    )
    .await?;
    assert_eq!(kind.code, "CHEM");
    let skill = skills::save_skill(
        &manager,
        NewSkill {
            code: "gc".into(),
            name: "GC operation".into(),
            type_code: "CHEM".into(),
            level: Some(3),
            note: None,
        },
    )
    .await?;
    assert_eq!((skill.code.as_str(), skill.level), ("GC", 3));
    assert_eq!(skill.type_name.as_deref(), Some("Chemical"));

    actions::add_position(
        &handle,
        NewPosition {
            code: "TECHNICIAN".into(),
            name: "Technician".into(),
            collar: "white".into(),
            sort_order: None,
        },
    )
    .await?;
    let need = skills::set_position_skill(
        &manager,
        NewPositionSkill {
            position: "TECHNICIAN".into(),
            skill: "GC".into(),
            required_level: 4,
        },
    )
    .await?;
    assert_eq!(need.required_level, 4);

    let ada = actions::create(&handle, "system", a_card("Ada", Some("TECHNICIAN"))).await?;
    let ben = actions::create(&handle, "system", a_card("Ben", Some("TECHNICIAN"))).await?;
    skills::set_skill(
        &manager,
        NewEmployeeSkill {
            employee: None,
            id: Some(ada.id.clone()),
            version: None,
            skill: Some("GC".into()),
            skill_code: None,
            level: 4,
            years: Some(rust_decimal::Decimal::new(45, 1)),
            note: None,
            assessed_on: Some("2026-09-01".into()),
        },
    )
    .await?;

    let gap = skills::gap(&handle).await?;
    let row = gap.first().expect("one requirement");
    assert_eq!(
        (row.position_code.as_str(), row.people, row.covered),
        ("TECHNICIAN", 2, 1)
    );
    assert_eq!(row.gaps, 1);

    // A level below the need does not cover it.
    skills::set_skill(
        &manager,
        NewEmployeeSkill {
            employee: None,
            id: Some(ben.id.clone()),
            version: None,
            skill: Some("GC".into()),
            skill_code: None,
            level: 2,
            years: None,
            note: None,
            assessed_on: None,
        },
    )
    .await?;
    let gap = skills::gap(&handle).await?;
    assert_eq!((gap[0].people, gap[0].covered, gap[0].gaps), (2, 1, 1));

    // A résumé line, and a training recorded through the published door.
    skills::add_resume(
        &manager,
        NewResumeLine {
            employee: None,
            id: Some(ada.id.clone()),
            version: None,
            kind: "experience".into(),
            title: "Laboratory technician".into(),
            organization: Some("Ankara University".into()),
            from_day: Some("2020-09-01".into()),
            to_day: None,
            detail: None,
        },
    )
    .await?;
    xlarge_module_employees::published::record_training(
        &handle,
        &ada.id,
        "GC operation",
        "2026-09-10",
        "training_record:one",
    )
    .await?;
    // The same source again writes no second line.
    xlarge_module_employees::published::record_training(
        &handle,
        &ada.id,
        "GC operation",
        "2026-09-10",
        "training_record:one",
    )
    .await?;
    let lines = skills::resume(&handle, &ada.id).await?;
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().any(|line| line.kind == "training"));
    Ok(())
}
