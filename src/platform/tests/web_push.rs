//! Web Push (spec 178, B47): a person subscribes, a notice goes out once, and
//! a push service that answers 410 loses that subscription. The push service
//! in this test is in this process. The signing key and the browser's auth
//! secret are sealed and left out of a takeout.

use std::collections::VecDeque;
use std::sync::{Arc, LazyLock, Mutex};

use futures::future::BoxFuture;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::egress::{self, Answer, Egress, Outgoing};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::notify::{self, Level, Message, To};
use xlarge_platform::second_step::{self, Key};
use xlarge_platform::tenant::{self, NewTenant};
use xlarge_platform::web_push::{self, Device};

type Future<T> = BoxFuture<'static, Result<T>>;

static KEY: LazyLock<Key> = LazyLock::new(Key::generate);

const ENDPOINT: &str = "https://push.example.com/subscription/ada";

struct Script {
    seen: Mutex<Vec<Outgoing>>,
    answers: Mutex<VecDeque<u16>>,
}

impl Script {
    fn new(answers: Vec<u16>) -> Arc<Self> {
        Arc::new(Self {
            seen: Mutex::new(Vec::new()),
            answers: Mutex::new(answers.into()),
        })
    }

    fn egress(self: &Arc<Self>) -> Egress {
        let script = Arc::clone(self);
        let resolve: egress::Resolve = Arc::new(|_host: String| -> Future<Vec<std::net::IpAddr>> {
            Box::pin(async { Ok(vec!["93.184.216.34".parse().expect("an address")]) })
        });
        let send: egress::Deliver = Arc::new(move |outgoing: Outgoing| -> Future<Answer> {
            let script = Arc::clone(&script);
            Box::pin(async move {
                let status = script
                    .answers
                    .lock()
                    .expect("answers")
                    .pop_front()
                    .expect("a scripted answer");
                script.seen.lock().expect("seen").push(outgoing);
                Ok(Answer {
                    status,
                    body: Vec::new(),
                })
            })
        });
        Egress::stand_in(resolve, send)
    }

    fn seen(&self) -> Vec<Outgoing> {
        self.seen.lock().expect("seen").clone()
    }
}

async fn ready() -> Result<(Db, Handle)> {
    second_step::serve(second_step::Served {
        key: || Some(&*KEY),
        everybody: || false,
        issuer: || "XL".to_string(),
    });
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        NewTenant {
            key: "acme".into(),
            name: "Acme Laboratory".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    Ok((db, handle))
}

async fn subscriptions(handle: &Handle) -> Result<Vec<serde_json::Value>> {
    let mut response = handle
        .conn()
        .query("SELECT * FROM push_subscription")
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

#[tokio::test]
async fn a_notice_goes_out_once_a_closed_account_gets_none_and_a_gone_subscription_is_removed()
-> Result<()> {
    let script = Script::new(vec![201, 410, 201]);
    assert!(egress::stand_in_for_this_process(script.egress()));
    let (db, handle) = ready().await?;
    let user = identity::create_user(
        &handle,
        NewUser {
            email: "ada@acme.example".into(),
            name: "Ada".into(),
            role: Role::Staff,
            password: Some("local-password".into()),
        },
    )
    .await?;

    let before = notify::raise(
        &handle,
        Message::to(To::Person(user.id.clone()), "shell.notifications").once_about("push", "none"),
    )
    .await?;
    assert!(before.is_some());
    assert!(script.seen().is_empty(), "no subscription, no call");

    let prepared = web_push::prepare(&handle).await?;
    let public_key = prepared["publicKey"].as_str().expect("a public key");
    assert!(!public_key.is_empty());
    assert!(!prepared.to_string().contains("sealed"), "{prepared}");

    let device = Device::generate();
    let saved =
        web_push::subscribe(&handle, &user.id, ENDPOINT, &device.p256dh, &device.auth).await?;
    assert_eq!(saved["subscribed"], true);
    assert!(saved.get("auth").is_none(), "{saved}");
    assert_eq!(subscriptions(&handle).await?.len(), 1);

    let first = notify::raise(
        &handle,
        Message::to(To::Person(user.id.clone()), "shell.notifications")
            .at(Level::Info)
            .with(serde_json::json!({ "name": "Ada" }))
            .once_about("push", "one"),
    )
    .await?;
    assert!(first.is_some());
    let again = notify::raise(
        &handle,
        Message::to(To::Person(user.id.clone()), "shell.notifications").once_about("push", "one"),
    )
    .await?;
    assert!(again.is_none(), "the same notice is not raised twice");
    let seen = script.seen();
    assert_eq!(seen.len(), 1, "one notice, one call");
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].url, ENDPOINT);
    let header = |name: &str| -> String {
        seen[0]
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    };
    assert_eq!(header("content-encoding"), "aes128gcm");
    assert_eq!(header("ttl"), "86400");
    let authorization = header("authorization");
    assert!(authorization.starts_with("vapid t="), "{authorization}");
    assert!(
        authorization.contains(&format!(", k={public_key}")),
        "{authorization}"
    );
    let opened = device.open(&seen[0].body).expect("the browser can open it");
    let payload: serde_json::Value = serde_json::from_slice(&opened).expect("json");
    assert!(
        payload["body"]
            .as_str()
            .unwrap_or("")
            .contains("Notifications")
            || payload["body"].as_str().unwrap_or("").contains("Bildirim"),
        "{payload}"
    );
    assert!(
        payload["title"].as_str().unwrap_or("").contains("A notice"),
        "{payload}"
    );

    let gone = notify::raise(
        &handle,
        Message::to(To::Person(user.id.clone()), "shell.notifications").once_about("push", "gone"),
    )
    .await?;
    assert!(gone.is_some());
    assert_eq!(script.seen().len(), 2);
    assert!(
        subscriptions(&handle).await?.is_empty(),
        "410 removes the browser"
    );

    let after = notify::raise(
        &handle,
        Message::to(To::Person(user.id.clone()), "shell.notifications").once_about("push", "after"),
    )
    .await?;
    assert!(after.is_some());
    assert_eq!(script.seen().len(), 2, "a removed browser is not called");

    // A closed account is not pushed, even while its browser keeps its
    // subscription; opening it again resumes the browser.
    let second = Device::generate();
    web_push::subscribe(&handle, &user.id, ENDPOINT, &second.p256dh, &second.auth).await?;
    identity::set_state(&handle, "ada@acme.example", identity::UserState::Disabled).await?;
    let closed = notify::raise(
        &handle,
        Message::to(To::Person(user.id.clone()), "shell.notifications")
            .once_about("push", "closed"),
    )
    .await?;
    assert!(closed.is_some(), "the bell row is still written");
    assert_eq!(script.seen().len(), 2, "a closed account is not pushed");
    assert_eq!(
        subscriptions(&handle).await?.len(),
        1,
        "its browser is kept"
    );

    identity::set_state(&handle, "ada@acme.example", identity::UserState::Active).await?;
    let open = notify::raise(
        &handle,
        Message::to(To::Person(user.id.clone()), "shell.notifications").once_about("push", "open"),
    )
    .await?;
    assert!(open.is_some());
    assert_eq!(script.seen().len(), 3, "an open account is pushed");

    let takeout = tenant::export(&db, &Store::in_memory(), "acme").await?;
    assert!(!takeout.contains("push_secret:"), "{takeout}");
    assert!(!takeout.contains("push_auth:"), "{takeout}");
    assert!(!takeout.contains(&device.auth), "{takeout}");
    Ok(())
}
