//! A person's own second step and the owner's requirement of it (spec 035),
//! on a server that keeps apps but whose product leaves the step off: turning
//! it on and off, an owner requiring it and resetting a lost phone, and how
//! long a session lasts by role. Through the registry, as a screen calls it.

use std::sync::LazyLock;

use chrono::{Duration, Utc};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, Credential, NewUser, Opened, Role};
use xlarge_platform::registry::Registry;
use xlarge_platform::second_step::{self, Key, Served};
use xlarge_platform::tenant::{self, NewTenant};

const PASSWORD: &str = "a long enough password";

static KEY: LazyLock<Key> = LazyLock::new(Key::generate);

/// This process's server: it keeps apps, its product asks nobody for them,
/// and a staff member's session lasts twelve hours where everybody else's
/// lasts thirty days.
fn serve() {
    second_step::serve(Served {
        key: || Some(&*KEY),
        everybody: || false,
        issuer: || "XL".to_string(),
    });
    identity::sessions_last(|role| match role {
        Role::Staff => Duration::hours(12),
        _ => Duration::days(identity::SESSION_DAYS),
    });
}

struct Shop {
    db: Db,
    handle: Handle,
    registry: Registry,
}

async fn ready() -> Result<Shop> {
    serve();
    let db = Db::in_memory().await?;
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
    for (email, role) in [
        ("owner@example.com", Role::Owner),
        ("accountant@example.com", Role::Accountant),
        ("staff@example.com", Role::Staff),
    ] {
        identity::create_user(
            &handle,
            NewUser {
                email: email.into(),
                name: email.into(),
                role,
                password: Some(PASSWORD.into()),
            },
        )
        .await?;
    }
    let mut registry = Registry::new();
    registry.add(xlarge_platform::actions::definitions())?;
    Ok(Shop {
        db,
        handle,
        registry,
    })
}

impl Shop {
    /// A right password, and what it opens.
    async fn sign_in(&self, email: &str) -> Result<Opened> {
        identity::sign_in_as_asked(&self.handle, email, Credential::Password(PASSWORD))
            .await
            .0
    }

    /// A session, for somebody nobody asks for a second step.
    async fn session(&self, email: &str) -> Result<String> {
        match self.sign_in(email).await? {
            Opened::Session(grant) => Ok(grant.token),
            Opened::Waiting(held) => panic!("{email} was asked for a code: {}", held.next),
        }
    }

    /// A session through both steps, for somebody who has an app.
    async fn stepped(&self, email: &str, secret: &[u8]) -> Result<String> {
        let Opened::Waiting(held) = self.sign_in(email).await? else {
            panic!("{email} was not asked for a code");
        };
        assert_eq!(held.next, second_step::ENTER);
        let grant = second_step::finish(
            &self.handle,
            &KEY,
            &held.token,
            &code(secret, 1),
            Utc::now(),
        )
        .await?;
        Ok(grant.token)
    }

    /// Another session through both steps, at `at`. The caller picks the
    /// instant, so two checks cannot land in one thirty-second step by
    /// reading the clock apart.
    async fn session_through_the_door(
        &self,
        secret: &[u8],
        at: chrono::DateTime<Utc>,
    ) -> Result<String> {
        let Opened::Waiting(held) = self.sign_in("accountant@example.com").await? else {
            panic!("not asked for a code");
        };
        let typed = format!(
            "{:06}",
            second_step::code_at(secret, second_step::step_of(at))
        );
        Ok(
            second_step::finish(&self.handle, &KEY, &held.token, &typed, at)
                .await?
                .token,
        )
    }

    async fn call(
        &self,
        token: &str,
        action: &str,
        input: serde_json::Value,
    ) -> Result<serde_json::Value> {
        let ctx = Ctx::open(&self.db, &Store::in_memory(), "acme", token).await?;
        self.registry.call(&ctx, action, input).await
    }

    /// The app set up from the account screen: the secret it scanned.
    async fn turn_on(&self, token: &str) -> Result<Vec<u8>> {
        let shown = self
            .call(token, "auth.second_step_setup", serde_json::json!({}))
            .await?;
        let secret = secret_of(shown["link"].as_str().expect("a link"));
        self.call(
            token,
            "auth.second_step_on",
            serde_json::json!({ "appCode": code(&secret, 0) }),
        )
        .await?;
        Ok(secret)
    }

    async fn id_of(&self, email: &str) -> Result<String> {
        Ok(identity::get_user(&self.handle, email).await?.id)
    }
}

/// What an app would read out of the link: the secret's bytes.
fn secret_of(link: &str) -> Vec<u8> {
    let encoded = link
        .split("secret=")
        .nth(1)
        .and_then(|rest| rest.split('&').next())
        .expect("a secret in the link");
    const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut bits: u64 = 0;
    let mut count = 0;
    let mut out = Vec::new();
    for c in encoded.chars() {
        bits = (bits << 5) | ALPHABET.find(c).expect("base32") as u64;
        count += 5;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}

/// The code the app shows now, or a step later.
fn code(secret: &[u8], steps_on: i64) -> String {
    format!(
        "{:06}",
        second_step::code_at(secret, second_step::step_of(Utc::now()) + steps_on)
    )
}

async fn is_open(handle: &Handle, token: &str) -> bool {
    identity::authenticate(handle, token).await.is_ok()
}

/// A person turns it on: the QR code and the link are shown, the app is kept
/// only after its first right code, their other sessions end and this one
/// goes on, and their next sign-in waits for the app's code.
#[tokio::test]
async fn a_person_turns_it_on_and_their_next_sign_in_waits_for_the_app() -> Result<()> {
    let shop = ready().await?;
    let here = shop.session("accountant@example.com").await?;
    let elsewhere = shop.session("accountant@example.com").await?;
    let own = shop
        .call(&here, "auth.second_step", serde_json::json!({}))
        .await?;
    assert_eq!(own["offered"], true);
    assert_eq!(own["on"], false);

    let shown = shop
        .call(&here, "auth.second_step_setup", serde_json::json!({}))
        .await?;
    let link = shown["link"].as_str().expect("a link");
    assert!(
        link.starts_with("otpauth://totp/XL:accountant@example.com?secret="),
        "{link}"
    );
    assert!(shown["qr"].as_str().expect("a QR code").contains("<svg"));
    // Shown again, the same secret: a reload shows the code already scanned.
    let again = shop
        .call(&here, "auth.second_step_setup", serde_json::json!({}))
        .await?;
    assert_eq!(again["link"], shown["link"]);
    let secret = secret_of(link);

    // Nothing is kept until a right code.
    let wrong = shop
        .call(
            &here,
            "auth.second_step_on",
            serde_json::json!({ "appCode": "000000" }),
        )
        .await
        .expect_err("a wrong code");
    assert_eq!(wrong.code, "identity.wrong_second_step_code");
    assert!(
        !second_step::has_app(&shop.handle, &shop.id_of("accountant@example.com").await?).await?
    );
    let on = shop
        .call(
            &here,
            "auth.second_step_on",
            serde_json::json!({ "appCode": code(&secret, 0) }),
        )
        .await?;
    assert_eq!(on["on"], true);
    assert!(is_open(&shop.handle, &here).await, "this session goes on");
    assert!(!is_open(&shop.handle, &elsewhere).await, "the others end");

    // The next sign-in waits for the app, and its code opens a session.
    let token = shop.stepped("accountant@example.com", &secret).await?;
    assert!(is_open(&shop.handle, &token).await);

    // Set up, it is never set up again from the account screen.
    let refused = shop
        .call(&here, "auth.second_step_setup", serde_json::json!({}))
        .await
        .expect_err("set up already");
    assert_eq!(refused.code, "identity.second_step_set_up_already");
    // And no way in that takes one step goes round it.
    let refused = identity::sign_in(&shop.handle, "accountant@example.com", PASSWORD)
        .await
        .expect_err("one step");
    assert_eq!(refused.code, "identity.second_step_needed");
    Ok(())
}

/// Turning it off asks for a current code from the app: without one it is
/// refused, and the fifth wrong one ends the session it was typed into. A
/// right one ends the person's other sessions, and the next sign-in takes
/// one step.
#[tokio::test]
async fn turning_it_off_asks_for_a_current_code() -> Result<()> {
    let shop = ready().await?;
    let first = shop.session("accountant@example.com").await?;
    let secret = shop.turn_on(&first).await?;

    let shared = shop.stepped("accountant@example.com", &secret).await?;
    for typed in 1..=5 {
        let refused = shop
            .call(
                &shared,
                "auth.second_step_off",
                serde_json::json!({ "appCode": "123456" }),
            )
            .await
            .expect_err("a wrong code");
        if typed < 5 {
            assert_eq!(refused.code, "identity.wrong_second_step_code");
        } else {
            assert_eq!(refused.code, "identity.second_step_too_many_wrong");
        }
    }
    assert!(
        !is_open(&shop.handle, &shared).await,
        "five wrong codes end it"
    );
    assert!(is_open(&shop.handle, &first).await, "and no other");

    // A code is taken once. One instant, then sixty and ninety seconds on:
    // two reads of the wall, those distances apart, fall in the same
    // thirty-second step when the first read sits on a boundary.
    let now = Utc::now();
    let me = identity::get_user(&shop.handle, "accountant@example.com").await?;
    let session = identity::authenticate(&shop.handle, &first)
        .await?
        .session
        .expect("a session");
    let third = shop
        .session_through_the_door(&secret, now + Duration::seconds(60))
        .await?;
    let off_at = now + Duration::seconds(90);
    let typed = format!(
        "{:06}",
        second_step::code_at(&secret, second_step::step_of(off_at))
    );
    second_step::turn_off(&shop.handle, &me, &session, &typed, off_at).await?;
    assert!(is_open(&shop.handle, &first).await);
    assert!(!is_open(&shop.handle, &third).await, "the others end");
    assert!(!second_step::has_app(&shop.handle, &me.id).await?);
    shop.session("accountant@example.com").await?;
    Ok(())
}

/// An owner requires it of everybody. Not before their own app is set up,
/// lest their switch shut them out; then a person's session the step did not
/// open is refused at once and theirs with an app go on, a person with none
/// sets one up at their next sign-in, nobody turns theirs off while it is
/// required, and the chain records requiring and lifting it.
#[tokio::test]
async fn an_owner_requires_it_of_everybody() -> Result<()> {
    let shop = ready().await?;
    let owner = shop.session("owner@example.com").await?;
    let staff = shop.session("staff@example.com").await?;
    let accountant = shop.session("accountant@example.com").await?;
    let accountant_secret = shop.turn_on(&accountant).await?;

    let shown = shop
        .call(
            &owner,
            "identity.second_step_requirement",
            serde_json::json!({}),
        )
        .await?;
    assert_eq!(shown["offered"], true);
    assert_eq!(shown["requirement"]["required"], false);
    let refused = shop
        .call(
            &owner,
            "identity.require_second_step",
            serde_json::json!({ "required": true, "version": 0 }),
        )
        .await
        .expect_err("their own first");
    assert_eq!(refused.code, "identity.second_step_own_first");
    // Nobody but an owner.
    let refused = shop
        .call(
            &accountant,
            "identity.require_second_step",
            serde_json::json!({ "required": true, "version": 0 }),
        )
        .await
        .expect_err("an owner's");
    assert_eq!(refused.code, "action.not_allowed");

    shop.turn_on(&owner).await?;
    let required = shop
        .call(
            &owner,
            "identity.require_second_step",
            serde_json::json!({ "required": true, "version": 0 }),
        )
        .await?;
    assert_eq!(required["requirement"]["required"], true);
    assert!(is_open(&shop.handle, &owner).await, "the owner's goes on");
    assert!(
        is_open(&shop.handle, &accountant).await,
        "so does one with an app"
    );
    let refused = identity::authenticate(&shop.handle, &staff)
        .await
        .expect_err("a session the step did not open");
    assert_eq!(refused.code, "identity.second_step_required");

    // The staff member sets an app up at their next sign-in.
    let Opened::Waiting(held) = shop.sign_in("staff@example.com").await? else {
        panic!("one step while it is required");
    };
    assert_eq!(held.next, second_step::SET_UP);
    let setup = second_step::setup(&shop.handle, &KEY, &held.token, "XL").await?;
    let staff_secret = secret_of(&setup.link);
    let staff = second_step::finish(
        &shop.handle,
        &KEY,
        &held.token,
        &code(&staff_secret, 0),
        Utc::now(),
    )
    .await?
    .token;
    assert!(is_open(&shop.handle, &staff).await);

    // Nobody turns theirs off while it is required.
    let refused = shop
        .call(
            &accountant,
            "auth.second_step_off",
            serde_json::json!({ "appCode": code(&accountant_secret, 1) }),
        )
        .await
        .expect_err("required");
    assert_eq!(refused.code, "identity.second_step_required_here");

    let lifted = shop
        .call(
            &owner,
            "identity.require_second_step",
            serde_json::json!({ "required": false, "version": 1 }),
        )
        .await?;
    assert_eq!(lifted["requirement"]["required"], false);
    let stale = shop
        .call(
            &owner,
            "identity.require_second_step",
            serde_json::json!({ "required": true, "version": 1 }),
        )
        .await
        .expect_err("read before the last change");
    assert_eq!(stale.code, "identity.second_step_stale");

    let said: Vec<_> = xlarge_platform::audit::all(&shop.handle)
        .await?
        .into_iter()
        .filter(|entry| entry.action == "identity.require_second_step")
        .map(|entry| {
            (
                entry.actor.clone(),
                entry.after.expect("after")["requirement"]["required"].clone(),
            )
        })
        .collect();
    let owner_id = shop.id_of("owner@example.com").await?;
    assert_eq!(
        said,
        vec![
            (owner_id.clone(), serde_json::json!(true)),
            (owner_id, serde_json::json!(false)),
        ]
    );
    Ok(())
}

/// An owner resets another person's app, for a lost phone: it is removed,
/// their sessions end, the chain names the owner, and the mail they are sent
/// says who and when with no code or link in it. Nobody else may, and an
/// owner's own is theirs to turn off with a code.
#[tokio::test]
async fn an_owner_resets_a_lost_phone() -> Result<()> {
    let shop = ready().await?;
    let owner = shop.session("owner@example.com").await?;
    let first = shop.session("accountant@example.com").await?;
    let secret = shop.turn_on(&first).await?;
    let second = shop.stepped("accountant@example.com", &secret).await?;
    let staff = shop.session("staff@example.com").await?;
    let accountant = shop.id_of("accountant@example.com").await?;

    for (token, refused) in [
        (&first, "action.not_allowed"),
        (&staff, "action.not_allowed"),
    ] {
        let err = shop
            .call(
                token,
                "identity.second_step_reset",
                serde_json::json!({ "id": accountant }),
            )
            .await
            .expect_err("an owner's");
        assert_eq!(err.code, refused);
    }
    let own = shop
        .call(
            &owner,
            "identity.second_step_reset",
            serde_json::json!({ "id": shop.id_of("owner@example.com").await? }),
        )
        .await
        .expect_err("their own");
    assert_eq!(own.code, "identity.second_step_reset_own");

    let reset = shop
        .call(
            &owner,
            "identity.second_step_reset",
            serde_json::json!({ "id": accountant }),
        )
        .await?;
    assert_eq!(reset["hadOne"], true);
    assert!(!second_step::has_app(&shop.handle, &accountant).await?);
    assert!(!is_open(&shop.handle, &first).await);
    assert!(!is_open(&shop.handle, &second).await);
    let entry = xlarge_platform::audit::all(&shop.handle)
        .await?
        .into_iter()
        .rfind(|entry| entry.action == "identity.second_step_reset")
        .expect("in the chain");
    assert_eq!(entry.actor, shop.id_of("owner@example.com").await?);
    // Not required here, so the next sign-in takes one step.
    shop.session("accountant@example.com").await?;

    let at = chrono::DateTime::parse_from_rfc3339("2026-10-08T14:03:00Z")
        .expect("a time")
        .with_timezone(&Utc);
    let (subject, body) = second_step::reset_mail("acme", at);
    assert!(
        body.contains("acme") && body.contains("2026-10-08 14:03 UTC"),
        "{body}"
    );
    assert!(!subject.is_empty());
    assert!(
        !body.contains("http") && !body.contains("://"),
        "no link: {body}"
    );
    assert!(
        !body
            .split(|c: char| !c.is_ascii_digit())
            .any(|run| run.len() == 6),
        "no code: {body}"
    );
    Ok(())
}

/// A product says how long a person's session lasts by role: twelve hours for
/// a staff member here, thirty days for everybody else. A role changed ends
/// every session the person holds, so one moved to shorter sessions keeps
/// none of the longer ones.
#[tokio::test]
async fn a_session_lasts_as_long_as_the_product_says_for_the_role() -> Result<()> {
    let shop = ready().await?;
    let Opened::Session(staff) = shop.sign_in("staff@example.com").await? else {
        panic!("one step");
    };
    let Opened::Session(owner) = shop.sign_in("owner@example.com").await? else {
        panic!("one step");
    };
    let hours = |grant: &identity::Grant| (grant.expires_at - Utc::now()).num_minutes();
    assert!(
        (11 * 60..=12 * 60).contains(&hours(&staff)),
        "{}",
        hours(&staff)
    );
    assert!(hours(&owner) > 29 * 24 * 60, "{}", hours(&owner));

    let Opened::Session(moved) = shop.sign_in("accountant@example.com").await? else {
        panic!("one step");
    };
    identity::set_role(&shop.handle, "accountant@example.com", Role::Staff).await?;
    assert!(!is_open(&shop.handle, &moved.token).await);
    let Opened::Session(again) = shop.sign_in("accountant@example.com").await? else {
        panic!("one step");
    };
    assert!(hours(&again) <= 12 * 60);
    Ok(())
}

/// The secret and the codes stay out of the chain: what turning an app on or
/// off records says it was done, never with which code; and an agent's
/// session takes no second step and cannot turn anybody's on or off.
#[tokio::test]
async fn the_codes_stay_out_of_the_chain_and_an_agent_takes_no_step() -> Result<()> {
    let shop = ready().await?;
    let token = shop.session("owner@example.com").await?;
    let secret = shop.turn_on(&token).await?;
    let typed = code(&secret, 1);
    shop.call(
        &token,
        "auth.second_step_off",
        serde_json::json!({ "appCode": typed }),
    )
    .await?;
    let chain =
        serde_json::to_string(&xlarge_platform::audit::all(&shop.handle).await?).expect("json");
    assert!(chain.contains("auth.second_step_on") && chain.contains("auth.second_step_off"));
    assert!(!chain.contains(&typed), "a code in the chain");
    assert!(!chain.contains("otpauth"), "a secret in the chain");

    shop.turn_on(&token).await?;
    let agent = identity::issue_agent_session(&shop.handle, "owner@example.com").await?;
    assert!(
        is_open(&shop.handle, &agent.token).await,
        "no step for an agent"
    );
    let refused = shop
        .call(
            &agent.token,
            "auth.second_step_setup",
            serde_json::json!({}),
        )
        .await
        .expect_err("a person's own");
    assert_eq!(refused.code, "agent.person_only");
    Ok(())
}

/// Eight at once (ADR 0014): the owner requiring the step while seven people
/// with no app sign in. Whichever came first, none of them keeps a session
/// the step did not open: each sign-in either waited for an app to be set up,
/// or opened a session that is refused at its next request. The guard is no
/// write the two share but a read of what was written, made at every request.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sign_in_as_the_owner_requires_it_keeps_no_session_without_the_step() -> Result<()> {
    let shop = ready().await?;
    let owner = shop.session("owner@example.com").await?;
    shop.turn_on(&owner).await?;
    let people: Vec<String> = (0..7).map(|n| format!("person{n}@example.com")).collect();
    for email in &people {
        identity::create_user(
            &shop.handle,
            NewUser {
                email: email.clone(),
                name: email.clone(),
                role: Role::Staff,
                password: Some(PASSWORD.into()),
            },
        )
        .await?;
    }
    let (db, token) = (shop.db.clone(), owner.clone());
    let requiring = tokio::spawn(async move {
        let mut registry = Registry::new();
        registry.add(xlarge_platform::actions::definitions())?;
        let ctx = Ctx::open(&db, &Store::in_memory(), "acme", &token).await?;
        registry
            .call(
                &ctx,
                "identity.require_second_step",
                serde_json::json!({ "required": true, "version": 0 }),
            )
            .await
    });
    let signing: Vec<_> = people
        .iter()
        .map(|email| {
            let (handle, email) = (shop.handle.clone(), email.clone());
            tokio::spawn(async move {
                identity::sign_in_as_asked(&handle, &email, Credential::Password(PASSWORD))
                    .await
                    .0
            })
        })
        .collect();
    requiring.await.expect("the owner")?;
    for one in signing {
        match one.await.expect("a sign-in")? {
            Opened::Waiting(held) => assert_eq!(held.next, second_step::SET_UP),
            Opened::Session(grant) => {
                let refused = identity::authenticate(&shop.handle, &grant.token)
                    .await
                    .expect_err("a session the step did not open");
                assert_eq!(refused.code, "identity.second_step_required");
            }
        }
    }
    Ok(())
}
