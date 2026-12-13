//! A rule that calls a webhook (spec 178). Its own process: serving a sealing
//! key here must not offer an app of one's own to the shared `it` binary.

use std::net::IpAddr;
use std::sync::{Arc, LazyLock, Mutex};

use xlarge_platform::activities;
use xlarge_platform::automation::{self, ActionIn, Put};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::egress::{Answer, Egress, Outgoing};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::second_step::{self, Key};
use xlarge_platform::tenant::{self, NewTenant};

static KEY: LazyLock<Key> = LazyLock::new(Key::generate);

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

fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    registry.add(activities::definitions())?;
    registry.add(automation::definitions())?;
    registry.about(activities::SUBJECTS)?;
    registry.open_to_rules("platform", &xlarge_platform::manifest()?.automation)?;
    Ok(registry)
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

async fn schedule(
    registry: &Registry,
    ctx: &Ctx,
    assignee: &str,
    summary: &str,
    due: &str,
) -> Result<serde_json::Value> {
    registry
        .call(
            ctx,
            "activities.schedule",
            serde_json::json!({
                "type": "todo",
                "summary": summary,
                "dueOn": due,
                "assignee": assignee,
            }),
        )
        .await
}

async fn rows(ctx: &Ctx, query: &str) -> Result<Vec<serde_json::Value>> {
    let mut response = ctx.handle().conn().query(query).await?;
    Ok(response.take(0)?)
}

fn network(
    look: Arc<Mutex<Option<Ctx>>>,
    seen: Arc<Mutex<Option<String>>>,
) -> (Egress, Arc<Mutex<Vec<Outgoing>>>) {
    let address: IpAddr = "93.184.216.34".parse().expect("an address");
    let sent = Arc::new(Mutex::new(Vec::new()));
    let kept = sent.clone();
    let egress = Egress::stand_in(
        Arc::new(move |_| Box::pin(async move { Ok(vec![address]) })),
        Arc::new(move |outgoing| {
            let failed = outgoing.url.contains("/fail");
            let record = outgoing.url.ends_with("/hook");
            let ctx = look.lock().expect("the probe").clone();
            let seen = seen.clone();
            kept.lock().expect("the list").push(outgoing);
            Box::pin(async move {
                if record
                    && let Some(ctx) = ctx
                    && let Ok(mut response) = ctx
                        .handle()
                        .conn()
                        .query("SELECT VALUE outcome FROM automation_run")
                        .await
                {
                    let outcomes: Vec<String> = response.take(0).unwrap_or_default();
                    *seen.lock().expect("the outcome") = outcomes.into_iter().next();
                }
                Ok(Answer {
                    status: if failed { 500 } else { 204 },
                    body: Vec::new(),
                })
            })
        }),
    );
    (egress, sent)
}

#[tokio::test]
async fn a_webhook_is_called_with_a_signed_body() -> Result<()> {
    second_step::serve(second_step::Served {
        key: || Some(&*KEY),
        everybody: || false,
        issuer: || "XL".to_string(),
    });
    let look = Arc::new(Mutex::new(None));
    let seen = Arc::new(Mutex::new(None));
    let (egress, sent) = network(look.clone(), seen.clone());
    assert!(automation::stand_in(egress));
    let (_db, ctx) = workspace().await?;
    let ada = person(&ctx, "ada@example.com", Role::Operator).await?;
    automation::save(
        &registry()?,
        &ctx,
        &ada,
        Put {
            name: "Hook".into(),
            model: "activity".into(),
            when: "created".into(),
            field: None,
            to_value: None,
            filter_field: Some("summary".into()),
            filter_equals: Some("Hook".into()),
            every_seconds: None,
            at_hour: None,
            actions: vec![ActionIn {
                kind: "webhook".into(),
                field: None,
                value: None,
                address: None,
                template: None,
                subject: None,
                body: None,
                activity_type: None,
                activity_summary: None,
                webhook_url: Some("https://93.184.216.34/hook".into()),
                secret: Some("signed-secret".into()),
            }],
        },
    )
    .await?;
    let registry = registry()?;
    *look.lock().expect("the probe") = Some(ctx.clone());
    schedule(&registry, &ctx, &ada, "Hook", "2026-10-20").await?;
    assert_eq!(
        seen.lock().expect("the outcome").as_deref(),
        Some("started"),
        "a run is not done until the webhook has answered"
    );
    let finished = rows(&ctx, "SELECT outcome FROM automation_run").await?;
    assert_eq!(finished.len(), 1, "{finished:?}");
    assert_eq!(finished[0]["outcome"], "done");
    let calls = sent.lock().expect("the list").clone();
    assert_eq!(calls.len(), 1, "{calls:?}");
    let header = calls[0]
        .headers
        .iter()
        .find(|(name, _)| name == "x-xl-signature")
        .map(|(_, value)| value.clone())
        .expect("a signature");
    let wanted = xlarge_platform::webhooks::signature(
        "signed-secret",
        ctx.now().timestamp(),
        &calls[0].body,
    );
    assert_eq!(header, wanted);
    assert!(calls[0].body.windows(4).any(|part| part == b"Hook"));
    let secret = rows(&ctx, "SELECT * FROM automation_secret").await?;
    let dumped = serde_json::to_string(&secret).expect("json");
    assert!(!dumped.contains("signed-secret"), "{dumped}");

    // A call that is answered, but not with a success, is not a missing address.
    automation::save(
        &registry,
        &ctx,
        &ada,
        Put {
            name: "Fail".into(),
            model: "activity".into(),
            when: "created".into(),
            field: None,
            to_value: None,
            filter_field: Some("summary".into()),
            filter_equals: Some("Fail".into()),
            every_seconds: None,
            at_hour: None,
            actions: vec![ActionIn {
                kind: "webhook".into(),
                field: None,
                value: None,
                address: None,
                template: None,
                subject: None,
                body: None,
                activity_type: None,
                activity_summary: None,
                webhook_url: Some("https://93.184.216.34/fail".into()),
                secret: Some("signed-secret".into()),
            }],
        },
    )
    .await?;
    schedule(&registry, &ctx, &ada, "Fail", "2026-10-20").await?;
    let refused = rows(
        &ctx,
        "SELECT detail FROM automation_run WHERE outcome = 'refused'",
    )
    .await?;
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(refused[0]["detail"], "automation.webhook_failed");
    Ok(())
}
