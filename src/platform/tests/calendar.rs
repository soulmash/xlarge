//! One month of every dated thing (spec 111): each module's entry asked as
//! the person, what they may not read left off, a module that fails leaving a
//! line while the rest is shown, and the items put on their days where the
//! workspace is.

use xlarge_platform::calendar::{self, Entry};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::{ActionDef, ActionKind, Registry};
use xlarge_platform::tenant::{self, NewTenant};

fn dates() -> Vec<ActionDef> {
    vec![
        ActionDef {
            name: "dates.due",
            permission: "dates.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "What falls due, by day",
            personal: &[],
            handler: |_, input| {
                Box::pin(async move {
                    // Answers for the range it was given, and one day outside.
                    let from = input["from"].as_str().unwrap_or_default().to_string();
                    Ok(serde_json::json!({ "rows": [
                        { "id": "a", "day": from, "title": "First of the month", "screen": "screen:dates.one" },
                        { "id": "b", "start": "2026-10-14T21:30:00Z", "title": "Late evening", "screen": "screen:dates.one", "tone": "warning" },
                        { "id": "c", "day": "2026-12-01", "title": "Next month", "screen": "screen:dates.one" },
                    ] }))
                })
            },
        },
        ActionDef {
            name: "dates.secret",
            permission: "dates.admin",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "What only a manager sees",
            personal: &[],
            handler: |_, _| {
                Box::pin(async {
                    Ok(serde_json::json!([
                        { "id": "s", "day": "2026-10-20", "title": "Salaries", "screen": "screen:dates.one" },
                    ]))
                })
            },
        },
        ActionDef {
            name: "dates.broken",
            permission: "dates.read",
            kind: ActionKind::Read,
            confirm: false,
            script_safe: true,
            summary: "A calendar that fails",
            personal: &[],
            handler: |_, _| Box::pin(async { Err(AppError::internal("dates.down")) }),
        },
    ]
}

fn entries() -> Vec<Entry> {
    ["dates.due", "dates.secret", "dates.broken", "nowhere.list"]
        .iter()
        .map(|action| Entry {
            module: action.split('.').next().unwrap_or_default().into(),
            action: (*action).into(),
            label: format!("{action}.label"),
        })
        .collect()
}

async fn person(db: &Db, email: &str, role: Role) -> Result<Ctx> {
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

#[tokio::test]
async fn a_month_is_what_each_module_answers_for_this_person_and_a_failing_one_leaves_a_line()
-> Result<()> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("Europe/Istanbul".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    xlarge_platform::entitlement::grant(&db, "acme", "dates", None, None).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    let manager = person(&db, "mia@example.com", Role::Manager).await?;
    let staff = person(&db, "sam@example.com", Role::Staff).await?;
    let mut registry = Registry::new();
    registry.add(dates())?;
    let october = chrono::NaiveDate::from_ymd_opt(2026, 10, 9).expect("a day");

    let month = calendar::month(&registry, &manager, &entries(), october).await?;
    assert_eq!(
        (month.first.as_str(), month.last.as_str()),
        ("2026-10-01", "2026-10-31")
    );
    assert_eq!(
        (month.previous.as_str(), month.next.as_str()),
        ("2026-09", "2026-11")
    );
    let shown: Vec<(&str, &str)> = month
        .items
        .iter()
        .map(|item| (item.day.as_str(), item.title.as_str()))
        .collect();
    // 21:30 UTC on the 14th is the 15th in Istanbul; the next month's item is
    // not this month's; a manager reads the salaries.
    assert_eq!(
        shown,
        [
            ("2026-10-01", "First of the month"),
            ("2026-10-15", "Late evening"),
            ("2026-10-20", "Salaries"),
        ]
    );
    assert_eq!(month.items[1].time.as_deref(), Some("00:30"));
    assert_eq!(month.items[1].tone.as_deref(), Some("warning"));
    // The broken one is a line, and the rest of the month is whole; the module
    // the workspace does not have is neither.
    assert!(month.incomplete);
    assert_eq!(month.missing.len(), 1);
    assert_eq!(month.missing[0].module, "dates");
    assert_eq!(month.missing[0].code, "dates.down");
    assert!(
        month
            .sources
            .iter()
            .all(|source| source.module != "nowhere")
    );

    // Somebody who may not read the salaries does not see them, and is told
    // of nothing missing for it.
    let theirs = calendar::month(&registry, &staff, &entries(), october).await?;
    assert!(theirs.items.iter().all(|item| item.title != "Salaries"));
    assert_eq!(theirs.missing.len(), 1, "only the broken one");

    // The month asked for: by its name, or the screen's period, or this one.
    let today = chrono::NaiveDate::from_ymd_opt(2026, 10, 14).expect("a day");
    for (input, first) in [
        (serde_json::json!({ "month": "2026-11" }), "2026-11-01"),
        (
            serde_json::json!({ "period": { "preset": "between", "from": "2027-02-01", "to": "2027-02-28" } }),
            "2027-02-01",
        ),
        (serde_json::json!({}), "2026-10-01"),
    ] {
        assert_eq!(
            calendar::asked_month(&input, today)?.to_string(),
            first,
            "{input}"
        );
    }
    let refused = calendar::asked_month(&serde_json::json!({ "month": "October" }), today)
        .expect_err("not a month");
    assert_eq!(refused.code, "calendar.bad_month");
    Ok(())
}
