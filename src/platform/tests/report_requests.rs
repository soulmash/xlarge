//! Report requests (spec 038), through the registry as the screens call them:
//! anybody asks, the leaders are told once, a leader answers with a file or a
//! note or refuses with a reason, the person who asked is told either way and
//! their own words are kept; nobody else decides, and two leaders deciding at
//! once are one answer and one refusal as stale.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::{self, NewAttachment, Retention, Store};
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::tenant;

struct World {
    db: Db,
    handle: Handle,
    registry: Registry,
}

async fn ready() -> Result<World> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        tenant::NewTenant {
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
    for (email, role) in [
        ("owner@example.com", Role::Owner),
        ("manager@example.com", Role::Manager),
        ("operator@example.com", Role::Operator),
        ("staff@example.com", Role::Staff),
        ("other@example.com", Role::Staff),
    ] {
        identity::create_user(
            &handle,
            NewUser {
                email: email.into(),
                name: email.split('@').next().unwrap_or(email).into(),
                role,
                password: None,
            },
        )
        .await?;
    }
    let mut registry = Registry::new();
    registry.add(xlarge_platform::report_requests::definitions())?;
    registry.about(xlarge_platform::report_requests::SUBJECTS)?;
    Ok(World {
        db,
        handle,
        registry,
    })
}

impl World {
    async fn as_(&self, email: &str) -> Result<Ctx> {
        identity::set_password(&self.handle, email, "a long enough password").await?;
        let grant = identity::sign_in(&self.handle, email, "a long enough password").await?;
        Ctx::open(&self.db, &Store::in_memory(), "acme", &grant.token).await
    }

    async fn call(
        &self,
        ctx: &Ctx,
        action: &str,
        input: serde_json::Value,
    ) -> Result<serde_json::Value> {
        self.registry.call(ctx, action, input).await
    }

    /// The notices with this code, to anybody.
    async fn told(&self, code: &str) -> Result<Vec<serde_json::Value>> {
        let mut response = self
            .handle
            .conn()
            .query("SELECT user, role, params FROM notification WHERE code = $code")
            .bind(("code", code.to_string()))
            .await
            .map_err(AppError::from)?;
        response.take(0).map_err(AppError::from)
    }
}

/// **Asked, answered with a file, and the person who asked is told** — and
/// what they asked for is still there, beside the answer.
#[tokio::test]
async fn a_request_is_asked_answered_with_a_file_and_the_asker_told() -> Result<()> {
    let world = ready().await?;
    let staff = world.as_("staff@example.com").await?;
    let need = "How many samples each customer sent last quarter";
    let asked = world
        .call(
            &staff,
            "reports.ask",
            serde_json::json!({ "title": "Samples by customer", "need": need }),
        )
        .await?;
    assert_eq!(asked["state"], "pending");
    assert_eq!(asked["said"]["code"], "reports.asked");
    // The leaders are told once: a notice to the managers' role, which the
    // owner reads too.
    let leaders = world.told("reports.asked_notice").await?;
    assert_eq!(leaders.len(), 1, "{leaders:?}");
    assert_eq!(leaders[0]["role"], "manager");
    assert_eq!(leaders[0]["params"]["title"], "Samples by customer");

    let manager = world.as_("manager@example.com").await?;
    let file = files::attach(
        &world.handle,
        &Store::in_memory(),
        &TenantId::parse("acme")?,
        &manager.principal().user,
        NewAttachment {
            name: "samples.csv",
            content_type: "text/csv",
            bytes: b"customer,samples\nAcme,12\n".to_vec(),
            about: None,
            retention: Retention::Ordinary,
        },
    )
    .await?;
    let answered = world
        .call(
            &manager,
            "reports.fulfil",
            serde_json::json!({
                "id": asked["id"], "version": asked["version"],
                "answer": "By month, attached", "file": file.id,
            }),
        )
        .await?;
    assert_eq!(answered["state"], "fulfilled");
    assert_eq!(answered["need"], need, "the asker's words are kept");
    assert_eq!(answered["answer"], "By month, attached");
    assert_eq!(answered["printed"]["file"], file.id.as_str());
    let kept = files::get(&world.handle, &file.id).await?;
    assert_eq!(
        kept.about.as_deref(),
        Some(format!("report_request:{}", asked["id"].as_str().expect("an id")).as_str())
    );
    let told = world.told("reports.fulfilled_notice").await?;
    assert_eq!(told.len(), 1);
    assert_eq!(
        told[0]["user"].as_str(),
        Some(staff.principal().user.as_str())
    );

    // The asker reads their own, with the answer and the file; another
    // member of staff is not shown it at all.
    let theirs = world
        .call(
            &staff,
            "reports.request",
            serde_json::json!({ "id": asked["id"] }),
        )
        .await?;
    assert_eq!(theirs["answer"], "By month, attached");
    let other = world.as_("other@example.com").await?;
    let hidden = world
        .call(
            &other,
            "reports.request",
            serde_json::json!({ "id": asked["id"] }),
        )
        .await
        .expect_err("somebody else's request");
    assert_eq!(hidden.code, "reports.no_such_request");
    let mine = world
        .call(&other, "reports.mine", serde_json::json!({}))
        .await?;
    assert_eq!(mine["rows"].as_array().expect("rows").len(), 0);
    Ok(())
}

/// **Refused with a reason**, which is required; the asker is told; and a
/// request is answered with something, or not at all.
#[tokio::test]
async fn a_request_is_refused_with_a_reason_and_the_asker_told() -> Result<()> {
    let world = ready().await?;
    let staff = world.as_("staff@example.com").await?;
    let asked = world
        .call(
            &staff,
            "reports.ask",
            serde_json::json!({ "title": "Turnaround", "need": "Our turnaround by week" }),
        )
        .await?;
    let owner = world.as_("owner@example.com").await?;
    let empty = world
        .call(
            &owner,
            "reports.fulfil",
            serde_json::json!({ "id": asked["id"], "version": 1, "answer": "  " }),
        )
        .await
        .expect_err("an answer of nothing");
    assert_eq!(empty.code, "reports.nothing_given");
    let no_reason = world
        .call(
            &owner,
            "reports.refuse",
            serde_json::json!({ "id": asked["id"], "version": 1 }),
        )
        .await
        .expect_err("a refusal without a reason");
    assert_eq!(no_reason.code, "field.required");
    let refused = world
        .call(
            &owner,
            "reports.refuse",
            serde_json::json!({ "id": asked["id"], "version": 1, "reason": "The performance screen shows it" }),
        )
        .await?;
    assert_eq!(refused["state"], "refused");
    assert_eq!(refused["need"], "Our turnaround by week");
    assert_eq!(world.told("reports.refused_notice").await?.len(), 1);
    // Decided once.
    let again = world
        .call(
            &owner,
            "reports.fulfil",
            serde_json::json!({ "id": asked["id"], "version": 2, "answer": "Here it is after all" }),
        )
        .await
        .expect_err("decided twice");
    assert_eq!(again.code, "reports.stale");
    Ok(())
}

/// **Only the leaders decide**: an operator and staff are refused at the
/// door; and they see their own requests, not everybody's.
#[tokio::test]
async fn only_the_leaders_decide() -> Result<()> {
    let world = ready().await?;
    let staff = world.as_("staff@example.com").await?;
    let asked = world
        .call(
            &staff,
            "reports.ask",
            serde_json::json!({ "title": "A", "need": "B" }),
        )
        .await?;
    for email in ["operator@example.com", "staff@example.com"] {
        let who = world.as_(email).await?;
        for action in ["reports.fulfil", "reports.refuse", "reports.requests"] {
            let refused = world
                .call(
                    &who,
                    action,
                    serde_json::json!({ "id": asked["id"], "version": 1, "answer": "x", "reason": "x" }),
                )
                .await
                .expect_err("not theirs");
            assert_eq!(refused.code, "action.not_allowed", "{email} {action}");
        }
    }
    let manager = world.as_("manager@example.com").await?;
    let everybody = world
        .call(
            &manager,
            "reports.requests",
            serde_json::json!({ "state": "pending" }),
        )
        .await?;
    assert_eq!(everybody["rows"].as_array().expect("rows").len(), 1);
    Ok(())
}

/// **Two leaders at once: one decides, the other is told it changed** —
/// eight of them answering at the version they all read, and one answer.
#[tokio::test]
async fn two_leaders_at_once_one_decides_the_other_is_told() -> Result<()> {
    let world = ready().await?;
    let staff = world.as_("staff@example.com").await?;
    let asked = world
        .call(
            &staff,
            "reports.ask",
            serde_json::json!({ "title": "A", "need": "B" }),
        )
        .await?;
    let owner = world.as_("owner@example.com").await?;
    let manager = world.as_("manager@example.com").await?;
    let mut answers = Vec::new();
    for at in 0..8 {
        let who = if at % 2 == 0 { &owner } else { &manager };
        answers.push(world.call(
            who,
            "reports.fulfil",
            serde_json::json!({ "id": asked["id"], "version": 1, "answer": format!("Answer {at}") }),
        ));
    }
    let answers = futures::future::join_all(answers).await;
    let through = answers.iter().filter(|answer| answer.is_ok()).count();
    assert_eq!(through, 1, "{through} of eight went through");
    for answer in &answers {
        if let Err(err) = answer {
            assert_eq!(err.code, "reports.stale", "{err:?}");
        }
    }
    assert_eq!(world.told("reports.fulfilled_notice").await?.len(), 1);
    Ok(())
}
