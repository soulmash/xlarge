//! SMS (spec 192): a missing key is said and calls nobody; one send, many and
//! a delivery report go through the port and are counted; a marketing message
//! honours the opt-out list; the key is sealed.

use std::sync::LazyLock;

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::second_step::{self, Key};
use xlarge_platform::sms::fake::{Asked, Fake};
use xlarge_platform::sms::{self, State};
use xlarge_platform::tenant::{self, NewTenant};

const PASSWORD: &str = "a long enough password";
static KEY: LazyLock<Key> = LazyLock::new(Key::generate);
static FAKE: LazyLock<Fake> = LazyLock::new(Fake::new);
static LOCK: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));

struct Ready {
    handle: Handle,
    owner: Ctx,
    registry: Registry,
}

async fn ready() -> Result<Ready> {
    second_step::serve(second_step::Served {
        key: || Some(&*KEY),
        everybody: || false,
        issuer: || "XL".to_string(),
    });
    let _ = sms::stand_in(&*FAKE);
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: Some("UTC".into()),
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_platform::entitlement::grant(&db, "acme", "communication", None, None).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_communication::migrate(&handle).await?;
    xlarge_module_partners::credits::top_up(&handle, 1_000, None, None).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@acme.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "owner@acme.com", PASSWORD).await?;
    let owner = Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await?;
    let mut registry = Registry::new();
    registry.add(xlarge_module_communication::actions::definitions())?;
    Ok(Ready {
        handle,
        owner,
        registry,
    })
}

async fn configured() -> Result<Ready> {
    let ready = ready().await?;
    ready
        .registry
        .call(
            &ready.owner,
            "communication.set_sms_settings",
            serde_json::json!({
                "open": true,
                "provider": "netgsm",
                "sender": "ACME",
                "key": "user\npass",
            }),
        )
        .await?;
    Ok(ready)
}

#[tokio::test]
async fn a_missing_key_is_shown_and_nothing_is_called() -> Result<()> {
    let _guard = LOCK.lock().await;
    let before = FAKE.calls();
    let ready = ready().await?;
    ready
        .handle
        .conn()
        .query("CREATE sms_settings SET id = 'the', open = true, provider = 'netgsm', sender = 'ACME', version = 1")
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    let shown = ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_settings",
            serde_json::json!({}),
        )
        .await?;
    assert_eq!(shown["open"], true);
    assert_eq!(shown["keySet"], false);
    assert_eq!(shown["missingKey"], true);
    let refused = ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_send",
            serde_json::json!({ "to": "0555 111 22 33", "body": "Hello" }),
        )
        .await;
    assert_eq!(
        refused.expect_err("no key").code,
        "communication.sms_not_configured"
    );
    assert_eq!(FAKE.calls(), before, "a missing key calls nobody");
    let wallet = xlarge_module_partners::credits::wallet(&ready.handle).await?;
    assert_eq!(wallet.left, 1_000, "a missing key spends nothing");
    Ok(())
}

#[tokio::test]
async fn one_message_is_sent_and_counted() -> Result<()> {
    let _guard = LOCK.lock().await;
    let ready = configured().await?;
    let before = FAKE.calls();
    FAKE.script([Ok("N-1".to_string())]);
    let sent = ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_send",
            serde_json::json!({ "to": "0555 111 22 33", "body": "Your receipt is ready" }),
        )
        .await?;
    assert_eq!(sent["id"], "N-1");
    assert_eq!(sent["to"], "+905551112233");
    let asked = FAKE.asked();
    assert_eq!(asked.len(), before + 1);
    match &asked[before] {
        Asked::Send(message) => {
            assert_eq!(message.to, "+905551112233");
            assert_eq!(message.body, "Your receipt is ready");
        }
        other => panic!("expected one send, got {other:?}"),
    }
    let counter = ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_counter",
            serde_json::json!({}),
        )
        .await?;
    assert_eq!(counter["sent"], 1);
    Ok(())
}

#[tokio::test]
async fn many_messages_go_through_the_same_port() -> Result<()> {
    let _guard = LOCK.lock().await;
    let ready = configured().await?;
    let before = FAKE.calls();
    FAKE.script([Ok("N-2".to_string()), Ok("N-3".to_string())]);
    let sent = ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_send_many",
            serde_json::json!({
                "to": ["0555 111 22 33", "0555 111 22 44"],
                "body": "The canteen is closed",
            }),
        )
        .await?;
    assert_eq!(sent["items"].as_array().expect("items").len(), 2);
    assert_eq!(FAKE.calls(), before + 2);
    Ok(())
}

#[tokio::test]
async fn a_delivery_report_moves_the_counter_row() -> Result<()> {
    let _guard = LOCK.lock().await;
    let ready = configured().await?;
    FAKE.script([Ok("N-3".to_string())]);
    FAKE.script_report([Ok(("delivered".to_string(), State::Delivered))]);
    ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_send",
            serde_json::json!({ "to": "0555 111 22 33", "body": "Hello" }),
        )
        .await?;
    let report = ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_report",
            serde_json::json!({ "id": "N-3" }),
        )
        .await?;
    assert_eq!(report["state"], "delivered");
    let counter = ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_counter",
            serde_json::json!({}),
        )
        .await?;
    assert_eq!(counter["byState"][0]["state"], "delivered");
    Ok(())
}

#[tokio::test]
async fn a_reader_cannot_ask_for_a_delivery_report() -> Result<()> {
    let _guard = LOCK.lock().await;
    let ready = configured().await?;
    FAKE.script([Ok("N-9".to_string())]);
    ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_send",
            serde_json::json!({ "to": "0555 111 22 33", "body": "Hello" }),
        )
        .await?;
    identity::create_user(
        &ready.handle,
        NewUser {
            email: "staff@acme.com".into(),
            name: "Staff".into(),
            role: Role::Staff,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&ready.handle, "staff@acme.com", PASSWORD).await?;
    let staff = Ctx::open(ready.owner.db(), &Store::in_memory(), "acme", &grant.token).await?;
    let refused = ready
        .registry
        .call(
            &staff,
            "communication.sms_report",
            serde_json::json!({ "id": "N-9" }),
        )
        .await;
    assert_eq!(refused.expect_err("a reader").code, "action.not_allowed");
    let counter = ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_counter",
            serde_json::json!({}),
        )
        .await?;
    assert_eq!(counter["byState"][0]["state"], "sent");
    Ok(())
}

#[tokio::test]
async fn marketing_honours_the_opt_out_list_and_a_receipt_still_goes() -> Result<()> {
    let _guard = LOCK.lock().await;
    let ready = configured().await?;
    ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_opt_out",
            serde_json::json!({ "phone": "0555 111 22 33", "reason": "asked" }),
        )
        .await?;
    let refused = ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_send",
            serde_json::json!({
                "to": "0555 111 22 33", "body": "A campaign", "kind": "marketing"
            }),
        )
        .await;
    assert_eq!(
        refused.expect_err("opted out").code,
        "communication.sms_opted_out"
    );
    FAKE.script([Ok("N-4".to_string())]);
    let before = FAKE.calls();
    ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_send",
            serde_json::json!({
                "to": "0555 111 22 33", "body": "Your receipt", "kind": "receipt"
            }),
        )
        .await?;
    assert_eq!(FAKE.calls(), before + 1, "a receipt is not marketing");
    Ok(())
}

#[tokio::test]
async fn the_key_is_sealed_and_never_answered() -> Result<()> {
    let _guard = LOCK.lock().await;
    let ready = configured().await?;
    let mut found = ready
        .handle
        .conn()
        .query("SELECT VALUE sealed FROM ONLY type::record('sms_secret', 'the')")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let sealed: Option<String> = found
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    let sealed = sealed.expect("a sealed key");
    assert_ne!(sealed, "user\npass");
    let shown = ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_settings",
            serde_json::json!({}),
        )
        .await?;
    assert_eq!(shown["keySet"], true);
    assert!(shown.get("key").is_none());
    Ok(())
}

#[tokio::test]
async fn a_long_sms_and_a_long_subject_are_refused() -> Result<()> {
    let _guard = LOCK.lock().await;
    let ready = ready().await?;
    let before = FAKE.calls();
    let refused = ready
        .registry
        .call(
            &ready.owner,
            "communication.sms_send",
            serde_json::json!({
                "to": "0555 111 22 33",
                "body": "a".repeat(20_001),
            }),
        )
        .await;
    assert_eq!(
        refused.expect_err("a long body").code,
        "communication.say_it"
    );
    assert_eq!(FAKE.calls(), before, "a long body calls nobody");
    let wallet = xlarge_module_partners::credits::wallet(&ready.handle).await?;
    assert_eq!(wallet.left, 1_000, "a long body spends nothing");
    let subject = ready
        .registry
        .call(
            &ready.owner,
            "communication.log_mail",
            serde_json::json!({
                "partner": "nobody",
                "subject": "a".repeat(201),
                "from": "ada@example.com",
            }),
        )
        .await;
    assert_eq!(
        subject.expect_err("a long subject").code,
        "communication.say_it"
    );
    Ok(())
}

/// A change saves what it names: a new sender leaves the switch on, a new key
/// alone keeps the switch, the provider and the sender, and an emptied sender
/// is taken off. The form opens with what is stored.
#[tokio::test]
async fn one_sms_setting_saved_alone_keeps_the_others() -> Result<()> {
    let ready = configured().await?;
    let save = |input: serde_json::Value| {
        ready
            .registry
            .call(&ready.owner, "communication.set_sms_settings", input)
    };
    let kept = |shown: &serde_json::Value| {
        serde_json::json!([shown["open"], shown["provider"], shown["sender"]])
    };
    let after = save(serde_json::json!({ "sender": "ACME LTD", "version": 1 })).await?;
    assert_eq!(
        kept(&after),
        serde_json::json!([true, "netgsm", "ACME LTD"])
    );
    let after = save(serde_json::json!({ "key": "user\nnewpass", "version": 2 })).await?;
    assert_eq!(
        kept(&after),
        serde_json::json!([true, "netgsm", "ACME LTD"])
    );
    let after = save(serde_json::json!({ "sender": " ", "open": false, "version": 3 })).await?;
    assert_eq!(kept(&after), serde_json::json!([false, "netgsm", null]));

    let screen = xlarge_catalog::SurfaceDef::parse(include_str!("../surfaces/sms.toml"))
        .expect("the SMS screen");
    for field in ["open", "provider", "sender"] {
        let one = screen
            .components
            .iter()
            .find(|c| c.id == field)
            .expect("the field");
        assert_eq!(
            one.properties["default"].as_str(),
            Some(format!("/settings/{field}").as_str())
        );
    }
    Ok(())
}
