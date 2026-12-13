//! The second step (spec 031), on the platform's own: the codes, the sealed
//! secret, and a sign-in that waits for its code, whoever writes.

use chrono::{Duration, Utc};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity::{self, Credential, NewUser, Role};
use xlarge_platform::second_step::{self, Key};

const PASSWORD: &str = "a long enough password";

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    let handle = db.tenant(&TenantId::parse("console")?).await?;
    identity::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some(PASSWORD.into()),
        },
    )
    .await?;
    Ok(handle)
}

/// The first step, as a product with a second one takes it.
async fn first_step(handle: &Handle) -> Result<second_step::Held> {
    identity::sign_in_for_a_second_step(handle, "owner@example.com", Credential::Password(PASSWORD))
        .await
        .0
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

/// Set up and signed in, as a test that starts after that needs: the secret,
/// and how far its steps have been used.
async fn set_up(handle: &Handle, key: &Key) -> Result<Vec<u8>> {
    set_up_at(handle, key, Utc::now()).await
}

/// Set up at one instant. The code and the check share it, so a step boundary
/// between the two reads cannot sign in with a different step than the test
/// thinks it used.
async fn set_up_at(handle: &Handle, key: &Key, now: chrono::DateTime<Utc>) -> Result<Vec<u8>> {
    let held = first_step(handle).await?;
    let shown = second_step::setup(handle, key, &held.token, "Company console").await?;
    let secret = secret_of(&shown.link);
    let typed = format!(
        "{:06}",
        second_step::code_at(&secret, second_step::step_of(now))
    );
    second_step::finish(handle, key, &held.token, &typed, now).await?;
    Ok(secret)
}

/// The codes are RFC 6238's own (Appendix B, SHA-1), six digits of them.
#[test]
fn the_codes_match_the_rfc() {
    let secret = b"12345678901234567890";
    for (time, expected) in [
        (59_i64, 287_082_u32),
        (1_111_111_109, 81_804),
        (1_111_111_111, 50_471),
        (1_234_567_890, 5_924),
        (2_000_000_000, 279_037),
        (20_000_000_000, 353_130),
    ] {
        assert_eq!(
            second_step::code_at(secret, time / second_step::STEP_SECONDS),
            expected,
            "at {time}"
        );
    }
    assert_eq!(second_step::base32(b"foobar"), "MZXW6YTBOI");
    assert_eq!(second_step::base32(b"f"), "MY");
    assert_eq!(second_step::base32(b""), "");
}

/// A key opens what it sealed and nothing else, and a server whose product
/// needs one and has none is told so before it starts.
#[test]
fn a_key_is_read_from_its_file_and_a_missing_one_stops_the_server() {
    let missing =
        Key::from_file(std::path::Path::new("/no/such/second-step.key")).expect_err("no key");
    assert_eq!(missing.code, "second_step.no_key");
    let path = std::env::temp_dir().join(format!("second-step-{}.key", xlarge_platform::new_id()));
    std::fs::write(&path, format!("{}\n", "ab".repeat(32))).expect("written");
    let key = Key::from_file(&path).expect("a key");
    assert_eq!(key.id().len(), 16);
    std::fs::write(&path, "not a key").expect("written");
    assert_eq!(
        Key::from_file(&path).expect_err("refused").code,
        "second_step.key_unusable"
    );
    let _ = std::fs::remove_file(path);
}

/// The first step alone opens no session; setting the app up shows a link an
/// app takes and keeps nothing until its first right code; that code opens a
/// session; and the next sign-in asks for a code rather than a new app.
#[tokio::test]
async fn the_first_step_alone_opens_nothing_and_a_right_code_opens_a_session() -> Result<()> {
    let handle = ready().await?;
    let key = Key::generate();
    let held = first_step(&handle).await?;
    assert_eq!(held.next, second_step::SET_UP);
    assert!(held.expires_at <= Utc::now() + Duration::minutes(second_step::WAIT_MINUTES));
    let refused = identity::authenticate(&handle, &held.token)
        .await
        .expect_err("a waiting sign-in is no session");
    assert_eq!(refused.code, "identity.second_step_needed");

    let shown = second_step::setup(&handle, &key, &held.token, "Company console").await?;
    for part in [
        "otpauth://totp/Company%20console:owner@example.com?secret=",
        "&issuer=Company%20console",
        "&algorithm=SHA1",
        "&digits=6",
        "&period=30",
    ] {
        assert!(shown.link.contains(part), "{part} in {}", shown.link);
    }
    assert!(shown.qr.contains("<svg"), "a QR code, drawn");
    // Shown again, the same secret: a reload shows the code already scanned.
    let again = second_step::setup(&handle, &key, &held.token, "Company console").await?;
    assert_eq!(again.link, shown.link);
    let secret = secret_of(&shown.link);
    assert_eq!(secret.len(), second_step::SECRET_BYTES);
    let owner = identity::get_user(&handle, "owner@example.com").await?;
    assert!(
        !second_step::has_app(&handle, &owner.id).await?,
        "kept only after its first right code"
    );

    let grant =
        second_step::finish(&handle, &key, &held.token, &code(&secret, 0), Utc::now()).await?;
    identity::authenticate(&handle, &grant.token).await?;
    assert!(second_step::has_app(&handle, &owner.id).await?);
    // The waiting sign-in is spent.
    assert_eq!(
        second_step::finish(&handle, &key, &held.token, &code(&secret, 1), Utc::now())
            .await
            .expect_err("spent")
            .code,
        "identity.second_step_ended"
    );

    // Next time: the code, and never a new app.
    let next = first_step(&handle).await?;
    assert_eq!(next.next, second_step::ENTER);
    assert_eq!(
        second_step::setup(&handle, &key, &next.token, "Company console")
            .await
            .expect_err("an app is kept")
            .code,
        "identity.second_step_set_up_already"
    );
    Ok(())
}

/// A code that signed somebody in is refused the second time; the next one
/// the app shows is taken.
#[tokio::test]
async fn a_code_is_taken_once() -> Result<()> {
    let handle = ready().await?;
    let key = Key::generate();
    // The step that signed in, and the check that refuses it, are the same
    // instant. A second read of the clock can fall in the next thirty-second
    // step, and that step's code is a new one the server still accepts.
    let now = Utc::now();
    let step = second_step::step_of(now);
    let secret = set_up_at(&handle, &key, now).await?;
    let held = first_step(&handle).await?;
    let taken = format!("{:06}", second_step::code_at(&secret, step));
    let used = second_step::finish(&handle, &key, &held.token, &taken, now)
        .await
        .expect_err("used already");
    assert_eq!(used.code, "identity.wrong_second_step_code");
    let next = format!("{:06}", second_step::code_at(&secret, step + 1));
    second_step::finish(&handle, &key, &held.token, &next, now).await?;
    Ok(())
}

/// Five wrong codes end that sign-in and do not lock the account: a new
/// sign-in goes through.
#[tokio::test]
async fn five_wrong_codes_end_the_sign_in_and_not_the_account() -> Result<()> {
    let handle = ready().await?;
    let key = Key::generate();
    let secret = set_up(&handle, &key).await?;
    let held = first_step(&handle).await?;
    for wrong in 1..=second_step::WRONG_CODES {
        let refused = second_step::finish(&handle, &key, &held.token, "000000", Utc::now())
            .await
            .expect_err("wrong");
        let expected = if wrong < second_step::WRONG_CODES {
            "identity.wrong_second_step_code"
        } else {
            "identity.second_step_ended"
        };
        assert_eq!(refused.code, expected, "the {wrong}th");
    }
    assert_eq!(
        second_step::finish(&handle, &key, &held.token, &code(&secret, 1), Utc::now())
            .await
            .expect_err("ended")
            .code,
        "identity.second_step_ended",
        "a right code after five wrong ones is too late"
    );
    let fresh = first_step(&handle).await?;
    second_step::finish(&handle, &key, &fresh.token, &code(&secret, 1), Utc::now()).await?;
    Ok(())
}

/// The secret cannot be read from the database, and the chain holds nothing
/// of it; another key opens nothing.
#[tokio::test]
async fn the_secret_is_unreadable_in_the_database() -> Result<()> {
    let handle = ready().await?;
    let key = Key::generate();
    let secret = set_up(&handle, &key).await?;
    let mut response = handle
        .conn()
        .query("SELECT * FROM authenticator; SELECT * FROM audit;")
        .await?;
    let rows: Vec<serde_json::Value> = response.take(0)?;
    let chain: Vec<serde_json::Value> = response.take(1)?;
    let stored = serde_json::to_string(&rows).expect("text");
    let base32 = second_step::base32(&secret);
    for shown in [base32.as_str(), &hex::encode(&secret)] {
        assert!(!stored.contains(shown), "the secret is readable: {stored}");
        assert!(
            !serde_json::to_string(&chain).expect("text").contains(shown),
            "the chain holds it"
        );
    }
    let held = first_step(&handle).await?;
    assert_eq!(
        second_step::finish(
            &handle,
            &Key::generate(),
            &held.token,
            &code(&secret, 1),
            Utc::now()
        )
        .await
        .expect_err("another key")
        .code,
        "second_step.not_opened"
    );
    Ok(())
}

/// An app that is set up is never replaced by a write, whoever writes it;
/// only the operator's command takes it away, ending the person's sessions,
/// and their next sign-in sets one up.
#[tokio::test]
async fn only_the_operator_takes_an_app_away() -> Result<()> {
    let handle = ready().await?;
    let key = Key::generate();
    let secret = set_up(&handle, &key).await?;
    let replaced = handle
        .conn()
        .query("UPDATE authenticator SET sealed = 'not this one'")
        .await?
        .check();
    assert!(
        replaced
            .expect_err("refused")
            .to_string()
            .contains("identity.second_step_set_up_already")
    );

    let held = first_step(&handle).await?;
    let grant =
        second_step::finish(&handle, &key, &held.token, &code(&secret, 1), Utc::now()).await?;
    assert!(second_step::reset(&handle, "owner@example.com").await?);
    assert!(
        identity::authenticate(&handle, &grant.token).await.is_err(),
        "their sessions end with it"
    );
    let owner = identity::get_user(&handle, "owner@example.com").await?;
    assert!(!second_step::has_app(&handle, &owner.id).await?);
    assert_eq!(first_step(&handle).await?.next, second_step::SET_UP);
    assert!(!second_step::reset(&handle, "owner@example.com").await?);
    Ok(())
}

/// Taking the app away that cannot end the old sessions must not keep the
/// app gone. Those sessions already passed the step, so they would stay
/// signed in without it.
#[tokio::test]
async fn a_refused_session_end_keeps_the_app() -> Result<()> {
    let handle = ready().await?;
    let key = Key::generate();
    let secret = set_up(&handle, &key).await?;
    let held = first_step(&handle).await?;
    let grant =
        second_step::finish(&handle, &key, &held.token, &code(&secret, 1), Utc::now()).await?;
    handle
        .conn()
        .query(
            "DEFINE EVENT OVERWRITE refuse_ending_a_session ON TABLE session
             WHEN $event = 'UPDATE'
                  AND $before.revoked_at = NONE
                  AND $after.revoked_at != NONE
             THEN { THROW '{\"code\":\"test.session_stays\"}' };",
        )
        .await?
        .check()?;

    let err = second_step::reset(&handle, "owner@example.com")
        .await
        .expect_err("the session could not be ended");
    assert_eq!(err.code, "test.session_stays");
    let owner = identity::get_user(&handle, "owner@example.com").await?;
    assert!(second_step::has_app(&handle, &owner.id).await?);
    identity::authenticate(&handle, &grant.token).await?;
    Ok(())
}

/// Restored on a server with another key, every app sealed under the old one
/// is taken away and counted; under the same key, none is.
#[tokio::test]
async fn a_restore_under_another_key_counts_the_apps_to_set_up_again() -> Result<()> {
    let handle = ready().await?;
    let key = Key::generate();
    set_up(&handle, &key).await?;
    assert_eq!(second_step::after_restore(&handle, &key).await?, 0);
    assert_eq!(
        second_step::after_restore(&handle, &Key::generate()).await?,
        1
    );
    assert_eq!(first_step(&handle).await?.next, second_step::SET_UP);
    Ok(())
}

/// A server with no sealing key keeps no app of a person's own and lets no
/// owner require one, and says so; one step opens a session there as before
/// (spec 035). Nothing in this process says the server keeps apps.
#[tokio::test]
async fn a_server_with_no_key_offers_no_app_of_ones_own() -> Result<()> {
    let handle = ready().await?;
    let owner = identity::get_user(&handle, "owner@example.com").await?;
    let own = second_step::own(&handle, &owner.id).await?;
    assert!(!own.offered && !own.on && !own.required, "{own:?}");
    let refused = second_step::setup_own(&handle, &owner, "no-session")
        .await
        .expect_err("no key");
    assert_eq!(refused.code, "identity.second_step_no_key");
    let refused = second_step::require(&handle, &owner.id, "owner", true, 0, Utc::now())
        .await
        .expect_err("no key");
    assert_eq!(refused.code, "identity.second_step_no_key");
    let (opened, _) =
        identity::sign_in_as_asked(&handle, "owner@example.com", Credential::Password(PASSWORD))
            .await;
    assert!(matches!(opened?, identity::Opened::Session(_)));
    Ok(())
}

/// A secret being set up belongs to the sign-in that showed it (spec 080).
///
/// It was the account's, shown to every sign-in until a first right code:
/// somebody with the password copied it in one window and waited for the
/// rightful person to scan the same one in another (a security audit,
/// 2026-10-11).
#[tokio::test]
async fn a_secret_being_set_up_is_its_own_sign_ins() -> Result<()> {
    let handle = ready().await?;
    let key = Key::generate();
    let theirs = first_step(&handle).await?;
    let mine = first_step(&handle).await?;
    assert_eq!(theirs.next, second_step::SET_UP);
    let copied = secret_of(
        &second_step::setup(&handle, &key, &theirs.token, "XL")
            .await?
            .link,
    );
    let scanned = secret_of(
        &second_step::setup(&handle, &key, &mine.token, "XL")
            .await?
            .link,
    );
    assert_ne!(copied, scanned, "two sign-ins are shown two secrets");
    // A reload shows the one already scanned.
    let again = secret_of(
        &second_step::setup(&handle, &key, &mine.token, "XL")
            .await?
            .link,
    );
    assert_eq!(again, scanned);

    // The other sign-in's secret opens nothing in this one.
    let refused = second_step::finish(&handle, &key, &mine.token, &code(&copied, 0), Utc::now())
        .await
        .expect_err("another sign-in's secret");
    assert_eq!(refused.code, "identity.wrong_second_step_code");
    second_step::finish(&handle, &key, &mine.token, &code(&scanned, 0), Utc::now()).await?;

    // Kept, and every other secret being set up is gone: the copy opens
    // nothing in the window it was copied from either.
    let mut left = handle
        .conn()
        .query("SELECT VALUE id FROM authenticator_setup")
        .await?;
    let left: Vec<serde_json::Value> = left.take(0)?;
    assert!(left.is_empty(), "{left:?}");
    let refused = second_step::finish(&handle, &key, &theirs.token, &code(&copied, 1), Utc::now())
        .await
        .expect_err("the copied secret is nobody's");
    assert_eq!(refused.code, "identity.wrong_second_step_code");
    let next = first_step(&handle).await?;
    assert_eq!(next.next, second_step::ENTER);
    second_step::finish(&handle, &key, &next.token, &code(&scanned, 1), Utc::now()).await?;
    Ok(())
}

/// Codes are counted before they are compared (spec 080): fifty at once at
/// one sign-in are cut at five, and the sign-in ends; the account does not
/// lock (ADR 0030).
#[tokio::test]
async fn a_burst_of_codes_is_cut_at_five() -> Result<()> {
    let handle = ready().await?;
    let key = std::sync::Arc::new(Key::generate());
    let secret = set_up(&handle, &key).await?;
    let held = first_step(&handle).await?;
    let now = second_step::step_of(Utc::now());
    // A code no step around now has.
    let wrong = (0..1_000_000u32)
        .map(|n| format!("{n:06}"))
        .find(|typed| {
            (now - 1..=now + 2)
                .all(|step| format!("{:06}", second_step::code_at(&secret, step)) != *typed)
        })
        .expect("a wrong code");
    let tries = (0..50).map(|_| {
        let (handle, key, token, wrong) = (
            handle.clone(),
            key.clone(),
            held.token.clone(),
            wrong.clone(),
        );
        tokio::spawn(async move {
            second_step::finish(&handle, &key, &token, &wrong, Utc::now())
                .await
                .expect_err("a wrong code")
                .code
        })
    });
    let answers = futures::future::join_all(tries).await;
    let compared = answers
        .iter()
        .filter(|answer| answer.as_deref().ok() == Some("identity.wrong_second_step_code"))
        .count();
    assert!(
        compared <= 4,
        "{compared} wrong codes were compared and answered as wrong"
    );
    let refused = second_step::finish(&handle, &key, &held.token, &code(&secret, 1), Utc::now())
        .await
        .expect_err("the sign-in ended");
    assert_eq!(refused.code, "identity.second_step_ended");
    // The account is not locked: the next sign-in takes its code.
    let next = first_step(&handle).await?;
    second_step::finish(&handle, &key, &next.token, &code(&secret, 1), Utc::now()).await?;
    Ok(())
}

/// A new password landing while a code is on its way (spec 080): either the
/// sign-in ends first and the code opens nothing, or the session it opened
/// ends with the others. Eight people, each one's code racing the end of
/// every session of theirs.
#[tokio::test]
async fn a_new_password_racing_a_code_leaves_no_session_open() -> Result<()> {
    let handle = ready().await?;
    let key = std::sync::Arc::new(Key::generate());
    let mut people = Vec::new();
    for n in 0..8 {
        let email = format!("person{n}@example.com");
        let user = identity::create_user(
            &handle,
            NewUser {
                email: email.clone(),
                name: format!("Person {n}"),
                role: Role::Staff,
                password: Some(PASSWORD.into()),
            },
        )
        .await?;
        let held =
            identity::sign_in_for_a_second_step(&handle, &email, Credential::Password(PASSWORD))
                .await
                .0?;
        let shown = second_step::setup(&handle, &key, &held.token, "XL").await?;
        let secret = secret_of(&shown.link);
        second_step::finish(&handle, &key, &held.token, &code(&secret, 0), Utc::now()).await?;
        identity::revoke_all(&handle, &user.id).await?;
        let waiting =
            identity::sign_in_for_a_second_step(&handle, &email, Credential::Password(PASSWORD))
                .await
                .0?;
        people.push((user.id, waiting.token, secret));
    }
    let mut racers = Vec::new();
    for (user, token, secret) in &people {
        let (h, k, t, typed) = (handle.clone(), key.clone(), token.clone(), code(secret, 1));
        racers.push(tokio::spawn(async move {
            let _ = second_step::finish(&h, &k, &t, &typed, Utc::now()).await;
        }));
        let (h, u) = (handle.clone(), user.clone());
        racers.push(tokio::spawn(async move {
            identity::revoke_all(&h, &u).await.expect("ended");
        }));
    }
    futures::future::join_all(racers).await;
    for (user, _, _) in &people {
        let mut open = handle
            .conn()
            .query(
                "SELECT VALUE id FROM session WHERE user = type::record('app_user', $user)
                 AND revoked_at IS NONE",
            )
            .bind(("user", user.clone()))
            .await?;
        let open: Vec<serde_json::Value> = open.take(0)?;
        assert!(open.is_empty(), "{user}: {open:?}");
    }
    Ok(())
}

/// A product that counts its own wrong second factor against the lock (the
/// console's one screen, spec 080): a right password does not clear the count
/// at the first step, so five wrong codes after five right passwords lock the
/// account; a right code opens the session and clears what was counted.
#[tokio::test]
async fn a_right_password_waiting_for_its_code_clears_nothing_yet() -> Result<()> {
    let handle = ready().await?;
    let key = Key::generate();
    let secret = set_up(&handle, &key).await?;
    let owner = identity::get_user(&handle, "owner@example.com").await?;

    // Right password, wrong code, counted by the product: twice, then a right
    // code clears the count.
    for _ in 0..2 {
        first_step(&handle).await?;
        assert!(!identity::count_failure(&handle, &owner.id).await?);
    }
    assert_eq!(
        identity::get_user(&handle, "owner@example.com")
            .await?
            .failed_attempts,
        2
    );
    let held = first_step(&handle).await?;
    second_step::finish(&handle, &key, &held.token, &code(&secret, 1), Utc::now()).await?;
    assert_eq!(
        identity::get_user(&handle, "owner@example.com")
            .await?
            .failed_attempts,
        0
    );

    // Five in a row lock it, and the right password no longer opens a sign-in.
    let mut locked = false;
    for _ in 0..5 {
        first_step(&handle).await?;
        locked = identity::count_failure(&handle, &owner.id).await?;
    }
    assert!(locked, "the fifth wrong code locked the account");
    let refused = first_step(&handle).await.expect_err("locked");
    assert_eq!(refused.code, "identity.bad_credentials");
    Ok(())
}
