//! Single sign-on through the product's own doors (spec 074): the owner
//! connects a provider on their screen, the sign-in screen shows its button
//! to a stranger, the browser leaves for the provider and comes back to the
//! workspace's own address whatever the request said, and the door answers a
//! session, the second step, or one refusal for every check. The secret is in
//! no answer, chain entry or takeout.
#![cfg(test)]

use std::sync::{Arc, LazyLock, Mutex};

use xlarge_platform::egress::{Answer, Outgoing};
use xlarge_platform::identity::Role;
use xlarge_platform::sso::fake::{Fake, Person, Twist};

use crate::walk_helpers::{Fixture, ready};

const CLIENT: &str = "xl-door";

static SECRET: LazyLock<String> =
    LazyLock::new(|| format!("cs-{}", xlarge_platform::ids::new_id()));

/// Every provider these tests made, each on a host of its own.
static PROVIDERS: LazyLock<Mutex<Vec<Arc<Fake>>>> = LazyLock::new(Default::default);

/// What one of them answers, for the test build's network (`no_network`).
pub(crate) fn answered(outgoing: &Outgoing) -> Option<Answer> {
    let providers = PROVIDERS.lock().expect("the providers").clone();
    providers
        .iter()
        .find_map(|provider| provider.answer(outgoing))
}

fn provider(host: &str) -> Arc<Fake> {
    let fake = Fake::new(host, CLIENT, &SECRET);
    PROVIDERS.lock().expect("the providers").push(fake.clone());
    fake
}

async fn act(
    fixture: &Fixture,
    token: Option<&str>,
    action: &str,
    context: serde_json::Value,
) -> (u16, serde_json::Value) {
    fixture
        .post(
            serde_json::json!({ "surfaceId": "", "action": action, "context": context }),
            token,
        )
        .await
}

async fn connect(fixture: &Fixture, fake: &Fake) -> serde_json::Value {
    let owner = fixture.owner().await;
    let (status, answer) = act(
        fixture,
        Some(&owner),
        "identity.connect_single_sign_on",
        serde_json::json!({
            "issuer": fake.issuer(), "clientId": CLIENT, "clientSecret": &*SECRET,
            "name": "Acme", "domains": "example.com",
        }),
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    answer
}

/// Leave for the provider through the door, sign in there, and come back
/// through the door: its status and answer.
async fn through(fixture: &Fixture, person: Person, twist: Twist) -> (u16, serde_json::Value) {
    let (status, away) = act(
        fixture,
        None,
        "auth.single_sign_on_start",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(status, 200, "{away}");
    let link = away["secretLink"].as_str().expect("the provider's address");
    let fake = PROVIDERS
        .lock()
        .expect("the providers")
        .iter()
        .find(|fake| link.starts_with(&fake.issuer()))
        .cloned()
        .expect("a provider of these tests");
    let back = fake.authorize(link, person, twist);
    act(
        fixture,
        None,
        "auth.single_sign_on",
        serde_json::json!({
            "flow": away["signInFlow"], "state": back.state, "code": back.code,
        }),
    )
    .await
}

async fn chain(fixture: &Fixture, action: &str) -> Vec<serde_json::Value> {
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let mut found = handle
        .conn()
        .query("SELECT * FROM audit WHERE action = $action")
        .bind(("action", action.to_string()))
        .await
        .expect("the chain");
    found.take(0).expect("entries")
}

/// The owner connects; the sign-in screen offers the button to a stranger;
/// the browser goes to the provider with the workspace's own return address
/// whatever the request named; it comes back with a session, written to the
/// chain as a single sign-on.
#[tokio::test]
async fn a_person_signs_in_through_the_door() {
    let fixture = ready().await;
    let fake = provider("idp-door.example");
    fixture.joins_as("staff@example.com", Role::Staff).await;

    let (_, door) = fixture.get("/api/v1/surface/auth.sign-in", None).await;
    // The button is on the screen, and nothing for it to show yet.
    assert!(!door.to_string().contains("\"singleSignOn\":{"), "{door}");

    let shown = connect(&fixture, &fake).await;
    assert_eq!(shown["returnAddress"], "https://acme.lab.example/sso");

    for screen in ["auth.sign-in", "auth.sign-in-with-code"] {
        let (status, door) = fixture
            .get(&format!("/api/v1/surface/{screen}"), None)
            .await;
        assert_eq!(status, 200, "{door}");
        let drawn = door.to_string();
        assert!(
            drawn.contains("\"singleSignOn\":{\"name\":\"Acme\"}"),
            "{drawn}"
        );
        assert!(drawn.contains("auth.single_sign_on_start"), "{drawn}");
    }

    // A return address in the request is not read.
    let (status, away) = act(
        &fixture,
        None,
        "auth.single_sign_on_start",
        serde_json::json!({
            "redirectUri": "https://elsewhere.example/steal",
            "returnTo": "https://elsewhere.example/",
        }),
    )
    .await;
    assert_eq!(status, 200, "{away}");
    assert_eq!(away["away"], true);
    // The flow the tab keeps: sealed, and nothing of the request readable in
    // it.
    let flow = away["signInFlow"].as_str().expect("a flow");
    assert!(flow.len() > 100, "{flow}");
    assert!(!flow.contains("acme"), "{flow}");
    let link = away["secretLink"].as_str().expect("an address");
    let asked: std::collections::HashMap<String, String> = link
        .split_once('?')
        .map_or("", |(_, pairs)| pairs)
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| {
            (
                name.to_string(),
                xlarge_door::http::percent_decoded(value).expect("percent-encoded"),
            )
        })
        .collect();
    assert_eq!(asked["redirect_uri"], "https://acme.lab.example/sso");
    assert!(!link.contains("elsewhere"), "{link}");

    let (status, grant) = through(
        &fixture,
        Person::new("staff@example.com", "subject-staff"),
        Twist::None,
    )
    .await;
    assert_eq!(status, 200, "{grant}");
    let token = grant["token"].as_str().expect("a session");
    let (status, _) = fixture
        .get("/api/v1/surface/notify.page", Some(token))
        .await;
    assert_eq!(status, 200, "the session opens the product");

    let signed_in = chain(&fixture, "auth.signed_in").await;
    assert!(
        signed_in
            .iter()
            .any(|entry| entry.to_string().contains("single_sign_on")),
        "{signed_in:?}"
    );
}

/// Every refusal answers the person the same: an expired token, a domain not
/// allowed and an address nobody has. The chain says which check it was.
#[tokio::test]
async fn every_refusal_at_the_door_says_the_same() {
    let fixture = ready().await;
    let fake = provider("idp-door-refuses.example");
    connect(&fixture, &fake).await;
    fixture.joins_as("staff@example.com", Role::Staff).await;
    let mut said = Vec::new();
    for (person, twist) in [
        (
            Person::new("staff@example.com", "subject-staff"),
            Twist::Expired,
        ),
        (
            Person::new("staff@elsewhere.example", "subject-elsewhere"),
            Twist::None,
        ),
        (
            Person::new("nobody@example.com", "subject-nobody"),
            Twist::None,
        ),
    ] {
        let (status, answer) = through(&fixture, person, twist).await;
        said.push((status, answer["code"].clone()));
    }
    for (status, code) in &said {
        assert_eq!(*status, 401);
        assert_eq!(code, "auth.single_sign_on_refused");
    }
    let refused = chain(&fixture, "auth.sign_in_refused").await;
    let text = serde_json::to_string(&refused).expect("text");
    for check in ["expired", "domain", "no_account"] {
        assert!(text.contains(check), "{check}: {text}");
    }
    // A provider that said no sends no code: the same words.
    let (status, answer) = act(
        &fixture,
        None,
        "auth.single_sign_on",
        serde_json::json!({ "state": "", "code": "" }),
    )
    .await;
    assert_eq!(status, 401);
    assert_eq!(answer["code"], "auth.single_sign_on_refused");
}

/// Somebody with an authenticator app comes back to the screen that asks for
/// its code, not to a session.
#[tokio::test]
async fn the_second_step_is_asked_after_single_sign_on() {
    let fixture = ready().await;
    let fake = provider("idp-door-second.example");
    connect(&fixture, &fake).await;
    fixture.joins_as("staff@example.com", Role::Staff).await;
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let user = xlarge_platform::identity::get_user(&handle, "staff@example.com")
        .await
        .expect("staff");
    handle
        .conn()
        .query(
            "CREATE authenticator SET user = type::record('app_user', $user),
                 sealed = 'sealed', key_id = '0123456789abcdef', confirmed_at = time::now()",
        )
        .bind(("user", user.id))
        .await
        .expect("an app")
        .check()
        .expect("kept");
    let (status, held) = through(
        &fixture,
        Person::new("staff@example.com", "subject-staff"),
        Twist::None,
    )
    .await;
    assert_eq!(status, 200, "{held}");
    assert_eq!(held["next"], xlarge_platform::second_step::ENTER);
}

/// The client secret is in no answer the owner is given, no screen, no chain
/// entry and no takeout.
#[tokio::test]
async fn the_secret_is_in_no_answer_chain_or_takeout() {
    let fixture = ready().await;
    let fake = provider("idp-door-secret.example");
    let connected = connect(&fixture, &fake).await;
    let owner = fixture.owner().await;
    let (_, read) = act(
        &fixture,
        Some(&owner),
        "identity.single_sign_on",
        serde_json::json!({}),
    )
    .await;
    let (status, screen) = fixture
        .get("/api/v1/surface/identity.single-sign-on", Some(&owner))
        .await;
    assert_eq!(status, 200, "{screen}");
    assert!(
        screen.to_string().contains("acme.lab.example/sso"),
        "{screen}"
    );
    for answer in [&connected, &read, &screen] {
        assert!(!answer.to_string().contains(&*SECRET), "{answer}");
    }
    let entries = chain(&fixture, "identity.connect_single_sign_on").await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert!(
        !serde_json::to_string(&entries)
            .expect("text")
            .contains(&*SECRET)
    );
    let takeout = xlarge_platform::tenant::export(&fixture.db, &fixture.files, "acme")
        .await
        .expect("a takeout");
    assert!(!takeout.contains(&*SECRET));
    assert!(!takeout.contains("sso_secret:"));

    // A manager does not even see the screen's action.
    let manager = fixture.joins(Role::Manager).await;
    let (status, _) = act(
        &fixture,
        Some(&manager),
        "identity.single_sign_on",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(status, 403);
}
