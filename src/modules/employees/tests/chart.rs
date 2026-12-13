//! The org chart and four eyes before somebody leaves (spec 118): a tree read
//! from the manager links, each after their manager; and, with the owner's
//! setting on, a leaving that waits for another person's yes, the asker's
//! refused.

use xlarge_module_employees::actions;
use xlarge_module_employees::chart::{self, SettingsChange};
use xlarge_module_employees::model::{Leaving, NewEmployee};
use xlarge_platform::approval;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

async fn workspace(db: &Db) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["employees", "departments"] {
        xlarge_platform::entitlement::grant(db, "acme", module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_employees::seed(&handle).await?;
    Ok(handle)
}

async fn signed_in(db: &Db, handle: &Handle, email: &str, role: Role) -> Result<Ctx> {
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
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

async fn a_card(handle: &Handle, name: &str, manager: Option<&str>) -> Result<String> {
    Ok(actions::create(
        handle,
        "system",
        NewEmployee {
            name: name.into(),
            phone: None,
            position: None,
            department: None,
            manager: manager.map(str::to_string),
            hired_at: Some("2020-01-01".into()),
        },
    )
    .await?
    .id)
}

#[tokio::test]
async fn the_org_chart_is_a_tree_each_after_their_manager() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db).await?;
    let ada = a_card(&handle, "Ada", None).await?;
    let bob = a_card(&handle, "Bob", Some(&ada)).await?;
    a_card(&handle, "Cem", Some(&bob)).await?;
    a_card(&handle, "Ali", Some(&ada)).await?;
    a_card(&handle, "Zoe", None).await?;
    let drawn = chart::org_chart(&handle).await?;
    let read: Vec<(&str, usize)> = drawn
        .items
        .iter()
        .map(|row| (row.name.as_str(), row.depth))
        .collect();
    assert_eq!(
        read,
        [("Ada", 0), ("Ali", 1), ("Bob", 1), ("Cem", 2), ("Zoe", 0)]
    );
    assert_eq!(drawn.items[3].label, "· · Cem");
    assert_eq!(drawn.items[0].reports, 2);
    // Somebody who has left is not on it, and those under them stand at the
    // top until somebody else is named.
    let bob_card = actions::get(&handle, &bob).await?;
    actions::leave(
        &handle,
        Leaving {
            id: bob.clone(),
            version: bob_card.version,
            left_at: "2026-10-13".into(),
            leaving_reason: None,
        },
    )
    .await?;
    let drawn = chart::org_chart(&handle).await?;
    let read: Vec<(&str, usize)> = drawn
        .items
        .iter()
        .map(|row| (row.name.as_str(), row.depth))
        .collect();
    assert_eq!(read, [("Ada", 0), ("Ali", 1), ("Cem", 0), ("Zoe", 0)]);
    Ok(())
}

#[tokio::test]
async fn with_four_eyes_on_a_leaving_waits_for_another_s_yes() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db).await?;
    let owner = signed_in(&db, &handle, "olga@example.com", Role::Owner).await?;
    let mia = signed_in(&db, &handle, "mia@example.com", Role::Manager).await?;
    let max = signed_in(&db, &handle, "max@example.com", Role::Manager).await?;
    let ada = a_card(&handle, "Ada", None).await?;
    // Off unless the owner says; a manager may not turn it on or off.
    assert!(!chart::settings(&handle).await?.leaving_needs_two);
    let refused = chart::set_settings(
        &mia,
        SettingsChange {
            id: None,
            version: 0,
            leaving_needs_two: true,
        },
    )
    .await
    .expect_err("a manager turned it on");
    assert_eq!(refused.code, "employees.owner_sets_this");
    let on = chart::set_settings(
        &owner,
        SettingsChange {
            id: None,
            version: 0,
            leaving_needs_two: true,
        },
    )
    .await?;
    assert!(on.leaving_needs_two);

    let card = actions::get(&handle, &ada).await?;
    let request = chart::ask_to_leave(
        &mia,
        &Leaving {
            id: ada.clone(),
            version: card.version,
            left_at: "2026-10-13".into(),
            leaving_reason: None,
        },
        "2026-10-13".into(),
    )
    .await?;
    assert!(!request.is_empty());
    assert!(
        !actions::get(&handle, &ada).await?.archived,
        "nothing is written yet"
    );
    // The asker may not say yes; another manager may.
    let effects = xlarge_module_employees::approvals::definitions();
    let mine = approval::inbox(&handle, &max.principal().user).await?;
    let step = mine.first().expect("a step waiting").id.clone();
    let refused = approval::decide(&mia, &effects, &step, "approved")
        .await
        .expect_err("the asker decided");
    assert_eq!(refused.code, "approvals.asker_cannot_decide");
    approval::decide(&max, &effects, &step, "approved").await?;
    let left = actions::get(&handle, &ada).await?;
    assert!(left.archived);
    assert_eq!(left.left_at.as_deref(), Some("2026-10-13"));
    Ok(())
}
