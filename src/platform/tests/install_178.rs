//! A member asks a manager to turn a module on (spec 178).

use xlarge_platform::activities::{self, Activity};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::entitlement;
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Opened, Role};
use xlarge_platform::install::{self, Ask, Decide};
use xlarge_platform::notify::{self, Notification};
use xlarge_platform::permission;
use xlarge_platform::tenant::{self, NewTenant};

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

async fn person(ctx: &Ctx, email: &str, role: Role) -> Result<String> {
    let user = identity::create_user(
        ctx.handle(),
        NewUser {
            email: email.into(),
            name: email.into(),
            role,
            password: None,
        },
    )
    .await?;
    Ok(user.id)
}

async fn signed(db: &Db, ctx: &Ctx, user: &str) -> Result<Ctx> {
    let grant = match identity::sign_in_vouched_for(
        ctx.handle(),
        &identity::get_by_id(ctx.handle(), user).await?,
    )
    .await?
    {
        Opened::Session(grant) => grant,
        Opened::Waiting(_) => panic!("no second step"),
    };
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

fn open_ones(groups: &activities::Groups) -> Vec<&Activity> {
    groups
        .overdue
        .iter()
        .chain(groups.today.iter())
        .chain(groups.planned.iter())
        .collect()
}

fn told(notices: &[Notification], code: &str) -> bool {
    notices.iter().any(|notice| notice.code == code)
}

fn about_this(activity: &Activity, id: &str) -> bool {
    activity.record_table.as_deref() == Some("install_request")
        && activity.record_id.as_deref() == Some(id)
        && activity.summary == "Turn on quality"
        && !activity.done
}

#[test]
fn the_request_table_is_readable_and_not_a_secret() {
    let schema = include_str!("../schema/tenant.surql");
    assert!(
        schema.contains(
            "DEFINE TABLE OVERWRITE install_request SCHEMAFULL PERMISSIONS FOR select FULL"
        )
    );
    assert!(!xlarge_platform::surql::PRIVATE.contains(&"install_request"));
    assert!(permission::allows(Role::Manager, "install.admin"));
    assert!(permission::allows(Role::Owner, "install.admin"));
    assert!(!permission::allows(Role::Operator, "install.admin"));
    assert!(!permission::allows(Role::Staff, "install.admin"));
    assert!(permission::allows(Role::Staff, "install.own"));
}

#[tokio::test]
async fn a_member_asks_and_a_manager_grants_and_the_asker_is_told() -> Result<()> {
    let (db, ctx) = workspace().await?;
    let owner = person(&ctx, "owner@acme.test", Role::Owner).await?;
    let manager = person(&ctx, "manager@acme.test", Role::Manager).await?;
    let operator = person(&ctx, "operator@acme.test", Role::Operator).await?;
    let staff = person(&ctx, "staff@acme.test", Role::Staff).await?;
    let as_staff = signed(&db, &ctx, &staff).await?;
    let as_manager = signed(&db, &ctx, &manager).await?;
    let as_owner = signed(&db, &ctx, &owner).await?;
    let as_operator = signed(&db, &ctx, &operator).await?;

    let asked = install::ask(
        &as_staff,
        Ask {
            module: "quality".into(),
        },
    )
    .await?;
    assert_eq!(asked.state, "open");
    assert_eq!(asked.module, "quality");
    assert_eq!(asked.asked_by, staff);
    let live = entitlement::live(&db, "acme").await?;
    assert!(
        !live.contains("quality"),
        "asking does not turn the module on"
    );

    let manager_open = activities::mine(&as_manager).await?;
    let owner_open = activities::mine(&as_owner).await?;
    let managers = open_ones(&manager_open);
    let owners = open_ones(&owner_open);
    assert!(
        managers
            .iter()
            .any(|activity| about_this(activity, &asked.id)),
        "{managers:?}"
    );
    assert!(
        owners
            .iter()
            .any(|activity| about_this(activity, &asked.id)),
        "{owners:?}"
    );
    assert!(open_ones(&activities::mine(&as_staff).await?).is_empty());
    assert!(open_ones(&activities::mine(&as_operator).await?).is_empty());

    let refused = install::grant(
        &as_operator,
        Decide {
            id: asked.id.clone(),
        },
    )
    .await
    .expect_err("an operator does not grant");
    assert_eq!(refused.code, "install.not_a_manager");

    let granted = install::grant(
        &as_manager,
        Decide {
            id: asked.id.clone(),
        },
    )
    .await?;
    assert_eq!(granted.state, "granted");
    assert_eq!(granted.decided_by.as_deref(), Some(manager.as_str()));
    assert!(entitlement::live(&db, "acme").await?.contains("quality"));
    assert!(open_ones(&activities::mine(&as_manager).await?).is_empty());
    assert!(open_ones(&activities::mine(&as_owner).await?).is_empty());
    let activity = managers
        .iter()
        .find(|activity| about_this(activity, &asked.id))
        .expect("the manager's to-do");
    let finished = activities::get(&as_manager, &activity.id).await?;
    assert!(finished.done);
    assert_eq!(finished.feedback.as_deref(), Some("Granted"));
    let notices = notify::unread(ctx.handle(), &staff, Role::Staff).await?;
    assert!(told(&notices, "install.told.granted"), "{notices:?}");

    let again = install::ask(
        &as_staff,
        Ask {
            module: "quality".into(),
        },
    )
    .await
    .expect_err("already on");
    assert_eq!(again.code, "install.already_on");
    let twice = install::grant(
        &as_manager,
        Decide {
            id: asked.id.clone(),
        },
    )
    .await
    .expect_err("already decided");
    assert_eq!(twice.code, "install.already_decided");
    Ok(())
}

#[tokio::test]
async fn a_manager_can_refuse_and_a_bad_ask_is_refused() -> Result<()> {
    let (db, ctx) = workspace().await?;
    let manager = person(&ctx, "manager@acme.test", Role::Manager).await?;
    let staff = person(&ctx, "staff@acme.test", Role::Staff).await?;
    let as_staff = signed(&db, &ctx, &staff).await?;
    let as_manager = signed(&db, &ctx, &manager).await?;

    let platform = install::ask(
        &as_staff,
        Ask {
            module: "identity".into(),
        },
    )
    .await
    .expect_err("a platform module");
    assert_eq!(platform.code, "install.not_a_module");
    let shaped = install::ask(
        &as_staff,
        Ask {
            module: "Not a module".into(),
        },
    )
    .await
    .expect_err("not a key");
    assert_eq!(shaped.code, "install.not_a_module");

    let asked = install::ask(
        &as_staff,
        Ask {
            module: "quality".into(),
        },
    )
    .await?;
    let second = install::ask(
        &as_staff,
        Ask {
            module: "quality".into(),
        },
    )
    .await
    .expect_err("already asked");
    assert_eq!(second.code, "install.already_asked");

    let refused = install::refuse(
        &as_manager,
        Decide {
            id: asked.id.clone(),
        },
    )
    .await?;
    assert_eq!(refused.state, "refused");
    assert!(!entitlement::live(&db, "acme").await?.contains("quality"));
    let notices = notify::unread(ctx.handle(), &staff, Role::Staff).await?;
    assert!(told(&notices, "install.told.refused"), "{notices:?}");
    assert!(open_ones(&activities::mine(&as_manager).await?).is_empty());

    let again = install::ask(
        &as_staff,
        Ask {
            module: "quality".into(),
        },
    )
    .await?;
    assert_eq!(again.state, "open");

    let alone = workspace().await?;
    let only = person(&alone.1, "only@acme.test", Role::Staff).await?;
    let as_only = signed(&alone.0, &alone.1, &only).await?;
    let nobody = install::ask(
        &as_only,
        Ask {
            module: "quality".into(),
        },
    )
    .await
    .expect_err("no manager");
    assert_eq!(nobody.code, "install.no_manager");
    Ok(())
}
