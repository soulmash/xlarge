//! An automation rule sends one SMS through the port (spec 195, spec 192).
//! Its own test binary, because the stand-in is one per process.

use std::sync::LazyLock;

use xlarge_platform::activities;
use xlarge_platform::automation::{self, ActionIn, Put};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::sms::{self, Message};
use xlarge_platform::tenant::{self, NewTenant};

static FAKE: LazyLock<sms::fake::Fake> = LazyLock::new(sms::fake::Fake::new);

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
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    Ok(user.id)
}

fn sms_action() -> ActionIn {
    ActionIn {
        kind: "sms".into(),
        field: None,
        value: None,
        address: Some("0555 111 22 33".into()),
        template: None,
        subject: None,
        body: Some("Hello {summary}".into()),
        activity_type: None,
        activity_summary: None,
        webhook_url: None,
        secret: None,
    }
}

#[tokio::test]
async fn a_created_record_sends_one_sms_through_the_port() -> Result<()> {
    let (db, ctx) = workspace().await?;
    let missing = sms::deliver(
        &ctx,
        Message {
            to: "+905551112233".into(),
            body: "Hi".into(),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(missing.code, "automation.sms_not_configured");
    assert!(sms::stand_in(&*FAKE));
    FAKE.script([Ok("m1".into())]);

    person(&ctx, "maya@example.com", Role::Manager).await?;
    let grant =
        identity::sign_in(ctx.handle(), "maya@example.com", "a long enough password").await?;
    let manager = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    let ada = person(&ctx, "ada@example.com", Role::Operator).await?;
    let mut registry = Registry::new();
    registry.add(activities::definitions())?;
    registry.add(automation::definitions())?;
    registry.about(activities::SUBJECTS)?;
    registry.open_to_rules("platform", &xlarge_platform::manifest()?.automation)?;
    registry
        .call(
            &manager,
            "automation.put",
            serde_json::to_value(Put {
                name: "Hello sms".into(),
                model: "activity".into(),
                when: "created".into(),
                field: None,
                to_value: None,
                filter_field: Some("summary".into()),
                filter_equals: Some("Hello".into()),
                every_seconds: None,
                at_hour: None,
                actions: vec![sms_action()],
            })
            .expect("the rule"),
        )
        .await?;
    registry
        .call(
            &ctx,
            "activities.schedule",
            serde_json::json!({
                "type": "todo",
                "summary": "Hello",
                "dueOn": "2026-10-20",
                "assignee": ada,
            }),
        )
        .await?;
    let asked = FAKE.asked();
    assert!(
        asked.iter().any(|call| matches!(
            call,
            sms::fake::Asked::Send(message)
                if message.to == "+905551112233" && message.body == "Hello Hello"
        )),
        "{asked:?}"
    );
    Ok(())
}
