//! The outbox (spec 076): a mail queued once, sent within the limits, tried
//! again when the mail server puts it off, given up after the fifth try, held
//! back when its address cannot receive, and sent once by however many
//! workers drain it at the same moment.

use std::sync::{Arc, Mutex};

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::mail::{Answer, Letter};
use xlarge_platform::outgoing::{self, Drained, Limits, Outgoing, Post};
use xlarge_platform::tenant::{self, NewTenant};

async fn workspace(db: &Db, key: &str, name: &str) -> Result<Ctx> {
    tenant::create(
        db,
        NewTenant {
            key: key.into(),
            name: name.into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: format!("owner@{key}.example"),
            name: "Owner".into(),
            role: Role::Owner,
            password: None,
        },
    )
    .await?;
    Ctx::system(db, &Store::in_memory(), key).await
}

async fn ready() -> Result<(Db, Ctx)> {
    let db = Db::in_memory().await?;
    let ctx = workspace(&db, "acme", "Acme Laboratory").await?;
    Ok((db, ctx))
}

fn a_mail(about: &str, address: &str) -> Outgoing {
    Outgoing {
        kind: "lab_reports.report".into(),
        about: about.into(),
        address: address.into(),
        subject: "Your report".into(),
        body: "It is ready.".into(),
        files: Vec::new(),
        draft: false,
        for_whom: None,
    }
}

/// A mail server that answers what it is told, and remembers what it took.
fn server(answer: Answer) -> (Post, Arc<Mutex<Vec<Letter>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = seen.clone();
    (
        Post::stand_in(move |letter| {
            kept.lock().expect("letters").push(letter.clone());
            answer.clone()
        }),
        seen,
    )
}

/// Make every waiting mail due now, as if its time had come.
async fn due_now(ctx: &Ctx) -> Result<()> {
    ctx.handle()
        .conn()
        .query("UPDATE mail SET next_at = time::now() - 1s, version += 1 WHERE state = 'waiting'")
        .await?
        .check()?;
    Ok(())
}

#[tokio::test]
async fn a_mail_is_queued_once_and_sent() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let first = outgoing::queue(&ctx, a_mail("sample:1@1", "lab@customer.example")).await?;
    assert!(first.is_some());
    // The same kind about the same thing to the same address, however it is
    // typed: once.
    assert!(
        outgoing::queue(&ctx, a_mail("sample:1@1", " LAB@customer.example "))
            .await?
            .is_none()
    );
    let refused = outgoing::queue(&ctx, a_mail("sample:1@1", "not an address"))
        .await
        .expect_err("not an address");
    assert_eq!(refused.code, "field.not_an_email");

    let (post, seen) = server(Answer::Taken);
    let done = outgoing::drain(&ctx, &post, Limits::default()).await?;
    assert_eq!(
        done,
        Drained {
            sent: 1,
            ..Drained::default()
        }
    );
    let letters = seen.lock().expect("letters").clone();
    assert_eq!(letters.len(), 1);
    assert_eq!(letters[0].to, "lab@customer.example");
    assert_eq!(letters[0].from_name, "Acme Laboratory");
    assert_eq!(letters[0].subject, "Your report");
    let sent = outgoing::get(ctx.handle(), &first.expect("queued").id).await?;
    assert_eq!(sent.state, "sent");
    assert!(sent.sent_at.is_some());
    // Sent is sent: a second pass hands nothing over.
    assert_eq!(
        outgoing::drain(&ctx, &post, Limits::default()).await?,
        Drained::default()
    );
    assert_eq!(seen.lock().expect("letters").len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_draft_waits_for_a_person() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let mut draft = a_mail("sample:2@1", "lab@customer.example");
    draft.draft = true;
    let kept = outgoing::queue(&ctx, draft).await?.expect("queued");
    assert_eq!(kept.state, "draft");
    let (post, seen) = server(Answer::Taken);
    outgoing::drain(&ctx, &post, Limits::default()).await?;
    assert!(seen.lock().expect("letters").is_empty());
    Ok(())
}

#[tokio::test]
async fn a_mail_put_off_is_tried_on_the_ladder_and_given_up_after_the_fifth_try() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let mail = outgoing::queue(&ctx, a_mail("sample:3@1", "lab@customer.example"))
        .await?
        .expect("queued");
    let (post, seen) = server(Answer::Later("mail.not_now 451".into()));
    let before = chrono::Utc::now();
    let done = outgoing::drain(&ctx, &post, Limits::default()).await?;
    assert_eq!(done.later, 1);
    let waiting = outgoing::get(ctx.handle(), &mail.id).await?;
    assert_eq!((waiting.state.as_str(), waiting.attempts), ("waiting", 1));
    assert_eq!(waiting.last_error.as_deref(), Some("mail.not_now 451"));
    let wait = (waiting.next_at - before).num_seconds();
    assert!((59..=62).contains(&wait), "a minute: {wait}");
    // Not due yet: nothing is tried.
    outgoing::drain(&ctx, &post, Limits::default()).await?;
    assert_eq!(seen.lock().expect("letters").len(), 1);

    for _ in 0..4 {
        due_now(&ctx).await?;
        outgoing::drain(&ctx, &post, Limits::default()).await?;
    }
    let given_up = outgoing::get(ctx.handle(), &mail.id).await?;
    assert_eq!(
        (given_up.state.as_str(), given_up.attempts),
        ("given_up", 5)
    );
    assert_eq!(seen.lock().expect("letters").len(), 5);
    let told: Vec<serde_json::Value> = ctx
        .handle()
        .conn()
        .query("SELECT code FROM notification WHERE rule = 'mail.given_up'")
        .await?
        .take(0)?;
    assert_eq!(told.len(), 1, "the owner is told once: {told:?}");
    Ok(())
}

#[tokio::test]
async fn an_address_that_cannot_receive_is_held_back() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let first = outgoing::queue(&ctx, a_mail("sample:4@1", "gone@customer.example"))
        .await?
        .expect("queued");
    let (post, seen) = server(Answer::Never {
        recipient: true,
        why: "mail.refused 550".into(),
    });
    let done = outgoing::drain(&ctx, &post, Limits::default()).await?;
    assert_eq!(done.held, 1);
    assert_eq!(outgoing::get(ctx.handle(), &first.id).await?.state, "held");

    // The next mail to it is held back without reaching the mail server.
    let second = outgoing::queue(&ctx, a_mail("sample:5@1", "Gone@customer.example"))
        .await?
        .expect("queued");
    let (taking, taken) = server(Answer::Taken);
    outgoing::drain(&ctx, &taking, Limits::default()).await?;
    assert_eq!(outgoing::get(ctx.handle(), &second.id).await?.state, "held");
    assert!(taken.lock().expect("letters").is_empty());
    assert_eq!(seen.lock().expect("letters").len(), 1);

    // A refusal for good that is not the address gives the mail up.
    let third = outgoing::queue(&ctx, a_mail("sample:6@1", "lab@customer.example"))
        .await?
        .expect("queued");
    let (refusing, _) = server(Answer::Never {
        recipient: false,
        why: "mail.refused 554".into(),
    });
    let done = outgoing::drain(&ctx, &refusing, Limits::default()).await?;
    let third = outgoing::get(ctx.handle(), &third.id).await?;
    assert_eq!(
        (
            third.state.as_str(),
            third.last_error.as_deref(),
            third.attempts,
            done.given_up,
            done.over_a_limit,
            done.taken_by_another,
            done.held,
            done.later,
            done.sent,
        ),
        ("given_up", Some("mail.refused 554"), 1, 1, 0, 0, 0, 0, 0),
        "next_at {} version {} created_at {}",
        third.next_at,
        third.version,
        third.created_at
    );
    Ok(())
}

#[tokio::test]
async fn past_the_hour_a_mail_waits_for_the_next_and_past_the_month_the_owner_is_told() -> Result<()>
{
    let (_db, ctx) = ready().await?;
    for n in 0..3 {
        outgoing::queue(
            &ctx,
            a_mail(&format!("sample:h{n}@1"), "lab@customer.example"),
        )
        .await?;
    }
    let (post, seen) = server(Answer::Taken);
    let hourly = Limits {
        per_hour: Some(2),
        ..Limits::default()
    };
    let done = outgoing::drain(&ctx, &post, hourly).await?;
    assert_eq!((done.sent, done.over_a_limit), (2, 1));
    assert_eq!(seen.lock().expect("letters").len(), 2);
    let now = chrono::Utc::now();
    let standing = outgoing::standing(ctx.handle(), hourly, now).await?;
    assert_eq!((standing.this_hour, standing.per_hour), (2, Some(2)));
    let waiting: Vec<serde_json::Value> = ctx
        .handle()
        .conn()
        .query("SELECT next_at, last_error FROM mail WHERE state = 'waiting'")
        .await?
        .take(0)?;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0]["last_error"], "mail.over_a_limit");
    let next: chrono::DateTime<chrono::Utc> =
        serde_json::from_value(waiting[0]["next_at"].clone()).expect("a moment");
    assert!(
        next > now && next <= now + chrono::Duration::hours(1),
        "the next hour: {next}"
    );
    // No try was spent on it.
    let attempts: Vec<i64> = ctx
        .handle()
        .conn()
        .query("SELECT VALUE attempts FROM mail WHERE state = 'waiting'")
        .await?
        .take(0)?;
    assert_eq!(attempts, vec![0]);

    // A month of three, two of them gone above (the month is counted with or
    // without its limit): the third goes, the next waits for next month, and
    // the owner is told once however often it is tried.
    let monthly = Limits {
        per_month: Some(3),
        ..Limits::default()
    };
    due_now(&ctx).await?;
    assert_eq!(outgoing::drain(&ctx, &post, monthly).await?.sent, 1);
    outgoing::queue(&ctx, a_mail("sample:m1@1", "lab@customer.example")).await?;
    assert_eq!(outgoing::drain(&ctx, &post, monthly).await?.over_a_limit, 1);
    due_now(&ctx).await?;
    assert_eq!(outgoing::drain(&ctx, &post, monthly).await?.over_a_limit, 1);
    let told: Vec<serde_json::Value> = ctx
        .handle()
        .conn()
        .query("SELECT code FROM notification WHERE rule = 'mail.month_full'")
        .await?
        .take(0)?;
    assert_eq!(told.len(), 1, "{told:?}");
    Ok(())
}

#[tokio::test]
async fn a_try_the_server_put_off_spends_nothing_of_the_hour() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let mail = outgoing::queue(&ctx, a_mail("sample:7@1", "lab@customer.example"))
        .await?
        .expect("queued");
    let hourly = Limits {
        per_hour: Some(1),
        ..Limits::default()
    };
    let (later, _) = server(Answer::Later("mail.unreachable".into()));
    outgoing::drain(&ctx, &later, hourly).await?;
    let now = chrono::Utc::now();
    assert_eq!(
        outgoing::standing(ctx.handle(), hourly, now)
            .await?
            .this_hour,
        0
    );
    due_now(&ctx).await?;
    let (taking, _) = server(Answer::Taken);
    assert_eq!(outgoing::drain(&ctx, &taking, hourly).await?.sent, 1);
    assert_eq!(outgoing::get(ctx.handle(), &mail.id).await?.state, "sent");
    Ok(())
}

#[tokio::test]
async fn the_servers_day_is_every_workspace_together() -> Result<()> {
    let db = Db::in_memory().await?;
    let one = workspace(&db, "one", "One").await?;
    let two = workspace(&db, "two", "Two").await?;
    outgoing::queue(&one, a_mail("sample:1@1", "lab@customer.example")).await?;
    outgoing::queue(&two, a_mail("sample:1@1", "lab@customer.example")).await?;
    let daily = Limits {
        per_day: Some(1),
        ..Limits::default()
    };
    let (post, seen) = server(Answer::Taken);
    assert_eq!(outgoing::drain(&one, &post, daily).await?.sent, 1);
    let second = outgoing::drain(&two, &post, daily).await?;
    assert_eq!((second.sent, second.over_a_limit), (0, 1));
    assert_eq!(seen.lock().expect("letters").len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_mail_carries_its_files() -> Result<()> {
    let (db, _) = ready().await?;
    let store = Store::in_memory();
    let ctx = Ctx::system(&db, &store, "acme").await?;
    let owner = identity::get_user(ctx.handle(), "owner@acme.example")
        .await?
        .id;
    let file = xlarge_platform::files::attach(
        ctx.handle(),
        &store,
        ctx.tenant(),
        &owner,
        xlarge_platform::files::NewAttachment {
            name: "report.pdf",
            content_type: "application/pdf",
            bytes: b"%PDF-1.7 a report".to_vec(),
            about: None,
            retention: xlarge_platform::files::Retention::Ordinary,
        },
    )
    .await?;
    let mut mail = a_mail("sample:8@1", "lab@customer.example");
    mail.files = vec![file.id.clone()];
    outgoing::queue(&ctx, mail).await?;
    let (post, seen) = server(Answer::Taken);
    outgoing::drain(&ctx, &post, Limits::default()).await?;
    let letters = seen.lock().expect("letters").clone();
    assert_eq!(letters[0].files.len(), 1);
    assert_eq!(letters[0].files[0].name, "report.pdf");
    assert_eq!(letters[0].files[0].bytes, b"%PDF-1.7 a report".to_vec());
    Ok(())
}

#[tokio::test]
async fn an_address_is_forgotten_ninety_days_after() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let mail = outgoing::queue(&ctx, a_mail("sample:9@1", "lab@customer.example"))
        .await?
        .expect("queued");
    let (post, _) = server(Answer::Taken);
    outgoing::drain(&ctx, &post, Limits::default()).await?;
    assert_eq!(outgoing::forget(ctx.handle()).await?, 0, "not yet");
    ctx.handle()
        .conn()
        .query(
            "UPDATE mail SET sent_at = time::now() - 91d, version += 1;
             UPSERT mail_held:old SET address = 'old@customer.example', held_at = time::now() - 91d;",
        )
        .await?
        .check()?;
    assert_eq!(outgoing::forget(ctx.handle()).await?, 1);
    let kept = outgoing::get(ctx.handle(), &mail.id).await?;
    assert_eq!((kept.state.as_str(), kept.address), ("sent", None));
    let held: Vec<serde_json::Value> = ctx
        .handle()
        .conn()
        .query("SELECT * FROM mail_held")
        .await?
        .take(0)?;
    assert!(held.is_empty(), "{held:?}");
    Ok(())
}

/// Eight workers drain one outbox at the same moment: how many mails were
/// handed over, and how many claims found the row already taken — the race,
/// seen to happen.
async fn eight_at_once(ctx: &Ctx, mails: usize) -> Result<(usize, usize)> {
    for n in 0..mails {
        outgoing::queue(
            ctx,
            a_mail(&format!("sample:r{n}@1"), "lab@customer.example"),
        )
        .await?;
    }
    let (post, seen) = server(Answer::Taken);
    let mut workers = Vec::new();
    for _ in 0..8 {
        let ctx = ctx.clone();
        let post = post.clone();
        workers.push(tokio::spawn(async move {
            outgoing::drain(&ctx, &post, Limits::default()).await
        }));
    }
    let (mut sent, mut lost) = (0, 0);
    for worker in workers {
        let done = worker.await.expect("a worker")?;
        sent += done.sent;
        lost += done.taken_by_another;
    }
    let letters = seen.lock().expect("letters").len();
    assert_eq!(letters, sent, "every mail handed over was counted once");
    let left: Vec<String> = ctx
        .handle()
        .conn()
        .query("SELECT VALUE state FROM mail WHERE state != 'sent'")
        .await?
        .take(0)?;
    assert!(left.is_empty(), "every mail was sent: {left:?}");
    Ok((letters, lost))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn eight_workers_send_each_mail_once() -> Result<()> {
    let (_db, ctx) = ready().await?;
    assert_eq!(eight_at_once(&ctx, 12).await?.0, 12);
    Ok(())
}

/// The same on a real SurrealDB, where eight transactions truly race (the
/// write-skew rule). A rehearsal, not a test: `just rehearse outbox`.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "a rehearsal: just rehearse outbox"]
async fn eight_workers_send_each_mail_once_on_a_real_database() -> Result<()> {
    let endpoint = std::env::var("XLARGE_REHEARSAL_DB").expect("XLARGE_REHEARSAL_DB");
    let db = Db::connect_as(
        &endpoint,
        "rehearsal",
        Some(xlarge_platform::db::Credentials {
            username: std::env::var("XLARGE_DB_USER").expect("XLARGE_DB_USER"),
            password: std::env::var("XLARGE_DB_PASS").expect("XLARGE_DB_PASS"),
            level: xlarge_platform::db::Level::Root,
        }),
    )
    .await?;
    let ctx = workspace(&db, "outbox", "Outbox").await?;
    let mut raced = 0;
    for round in 0..5 {
        let (sent, lost) = eight_at_once(&ctx, 20).await?;
        assert_eq!(sent, 20, "round {round}");
        raced += lost;
        ctx.handle().conn().query("DELETE mail").await?.check()?;
    }
    assert!(
        raced > 0,
        "no worker ever found a mail already claimed: nothing raced"
    );
    println!(
        "five rounds of eight workers over twenty mails: each sent once, {raced} claims lost to another worker"
    );
    Ok(())
}

/// Eight workers drain one outbox at the same moment under an hour of `cap`:
/// how many mails were handed over. The guard is one statement on the hour's
/// one row, `sent += 1 WHERE sent < $cap`, which every taker writes; the row is
/// born by an `INSERT IGNORE` that may ignore nothing but the row being there
/// already, as SurrealDB 3.3.4 makes it (spec 137).
async fn eight_under_a_cap(ctx: &Ctx, mails: usize, cap: i64) -> Result<usize> {
    for n in 0..mails {
        outgoing::queue(
            ctx,
            a_mail(&format!("sample:c{n}@1"), "lab@customer.example"),
        )
        .await?;
    }
    let (post, seen) = server(Answer::Taken);
    let limits = Limits {
        per_hour: Some(cap),
        ..Limits::default()
    };
    let mut workers = Vec::new();
    for _ in 0..8 {
        let ctx = ctx.clone();
        let post = post.clone();
        workers.push(tokio::spawn(async move {
            outgoing::drain(&ctx, &post, limits).await
        }));
    }
    let mut sent = 0;
    for worker in workers {
        sent += worker.await.expect("a worker")?.sent;
    }
    let letters = seen.lock().expect("letters").len();
    assert_eq!(letters, sent, "every mail handed over was counted once");
    let standing = outgoing::standing(ctx.handle(), limits, chrono::Utc::now()).await?;
    assert_eq!(
        standing.this_hour,
        i64::try_from(letters).expect("a count"),
        "the hour counts what went and nothing else"
    );
    Ok(letters)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn eight_workers_send_no_more_than_the_hour_allows() -> Result<()> {
    let (_db, ctx) = ready().await?;
    assert_eq!(eight_under_a_cap(&ctx, 12, 5).await?, 5);
    Ok(())
}

/// The same on a real SurrealDB, a new workspace each round so each round's
/// hour starts empty (the write-skew rule). A rehearsal, not a test:
/// `just rehearse outbox`.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "a rehearsal: just rehearse outbox"]
async fn eight_workers_send_no_more_than_the_hour_allows_on_a_real_database() -> Result<()> {
    let endpoint = std::env::var("XLARGE_REHEARSAL_DB").expect("XLARGE_REHEARSAL_DB");
    let db = Db::connect_as(
        &endpoint,
        "rehearsal",
        Some(xlarge_platform::db::Credentials {
            username: std::env::var("XLARGE_DB_USER").expect("XLARGE_DB_USER"),
            password: std::env::var("XLARGE_DB_PASS").expect("XLARGE_DB_PASS"),
            level: xlarge_platform::db::Level::Root,
        }),
    )
    .await?;
    for round in 0..5 {
        let ctx = workspace(&db, &format!("capped{round}"), "Capped").await?;
        assert_eq!(eight_under_a_cap(&ctx, 20, 5).await?, 5, "round {round}");
    }
    println!(
        "five rounds of eight workers over twenty mails under an hour of five: five sent each time"
    );
    Ok(())
}

#[tokio::test]
async fn a_mail_held_back_is_sent_again_and_its_address_allowed() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let mail = outgoing::queue(&ctx, a_mail("sample:10@1", "gone@customer.example"))
        .await?
        .expect("queued");
    let (refusing, _) = server(Answer::Never {
        recipient: true,
        why: "mail.refused 550".into(),
    });
    outgoing::drain(&ctx, &refusing, Limits::default()).await?;
    let held = outgoing::open(ctx.handle(), &mail.id).await?;
    assert!(held.may_send_again && !held.is_draft);

    // At a version somebody else moved: refused, nothing changed.
    let stale = outgoing::again(&ctx, &mail.id, held.mail.version - 1)
        .await
        .expect_err("stale");
    assert_eq!(stale.code, "mail.stale");
    let again = outgoing::again(&ctx, &mail.id, held.mail.version).await?;
    assert_eq!((again.state.as_str(), again.attempts), ("waiting", 0));
    let (taking, taken) = server(Answer::Taken);
    outgoing::drain(&ctx, &taking, Limits::default()).await?;
    assert_eq!(
        taken.lock().expect("letters").len(),
        1,
        "the address is allowed again"
    );
    assert_eq!(outgoing::get(ctx.handle(), &mail.id).await?.state, "sent");
    let refused = outgoing::again(&ctx, &mail.id, again.version + 2)
        .await
        .expect_err("a sent mail is not sent again");
    assert_eq!(refused.code, "mail.not_again");
    Ok(())
}

#[tokio::test]
async fn a_draft_is_corrected_and_sent_by_a_person() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let mut draft = a_mail("sample:11@1", "old@customer.example");
    draft.draft = true;
    let kept = outgoing::queue(&ctx, draft).await?.expect("queued");
    // The same report already queued for the new address.
    outgoing::queue(&ctx, a_mail("sample:11@1", "taken@customer.example")).await?;

    let corrected = outgoing::correct(
        &ctx,
        outgoing::Correcting {
            id: kept.id.clone(),
            version: kept.version,
            address: Some("new@customer.example".into()),
            subject: Some("Your report, corrected".into()),
            body: Some("   ".into()),
        },
    )
    .await?;
    assert_eq!(corrected.address.as_deref(), Some("new@customer.example"));
    assert_eq!(corrected.subject, "Your report, corrected");
    assert_eq!(
        corrected.body, "It is ready.",
        "an empty box keeps what was there"
    );
    let taken = outgoing::correct(
        &ctx,
        outgoing::Correcting {
            id: kept.id.clone(),
            version: corrected.version,
            address: Some("taken@customer.example".into()),
            subject: None,
            body: None,
        },
    )
    .await
    .expect_err("already queued for it");
    assert_eq!(taken.code, "mail.already_queued");
    // Queued again for the address it was corrected to: once.
    assert!(
        outgoing::queue(&ctx, a_mail("sample:11@1", "new@customer.example"))
            .await?
            .is_none()
    );

    let sent = outgoing::send_draft(&ctx, &kept.id, corrected.version).await?;
    assert_eq!(sent.state, "waiting");
    let not_a_draft = outgoing::correct(
        &ctx,
        outgoing::Correcting {
            id: kept.id.clone(),
            version: sent.version,
            address: None,
            subject: Some("Too late".into()),
            body: None,
        },
    )
    .await
    .expect_err("no longer a draft");
    assert_eq!(not_a_draft.code, "mail.not_a_draft");
    Ok(())
}

#[tokio::test]
async fn the_sent_mail_screen_lists_the_newest_first_and_says_where_it_stands() -> Result<()> {
    let (_db, ctx) = ready().await?;
    for n in 0..3 {
        outgoing::queue(
            &ctx,
            a_mail(&format!("sample:s{n}@1"), "lab@customer.example"),
        )
        .await?;
    }
    let (post, _) = server(Answer::Taken);
    let limits = Limits {
        per_hour: Some(20),
        per_month: Some(50),
        per_day: None,
    };
    outgoing::drain(&ctx, &post, limits).await?;
    let listing = outgoing::page(
        ctx.handle(),
        &xlarge_platform::page::Page {
            cursor: None,
            limit: Some(2),
            query: None,
        },
    )
    .await?;
    assert_eq!(listing.rows.len(), 2);
    assert_eq!(listing.rows[0].about, "sample:s2@1", "newest first");
    assert!(listing.next_cursor.is_some());
    let shown = outgoing::shown(&ctx, limits).await?;
    assert_eq!(
        (shown.hour.as_str(), shown.month.as_str()),
        ("3 / 20", "3 / 50")
    );
    assert_eq!(shown.reply_to, None);
    // Without a limit what went is still counted, and said alone.
    let unlimited = outgoing::shown(&ctx, Limits::default()).await?;
    assert_eq!(unlimited.hour, "3");
    Ok(())
}

#[tokio::test]
async fn answers_go_where_the_workspace_says() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let refused = outgoing::set_reply_to(&ctx, Some("not an address".into()), None)
        .await
        .expect_err("not an address");
    assert_eq!(refused.code, "field.not_an_email");
    outgoing::set_reply_to(&ctx, Some("lab@acme.example".into()), None).await?;
    outgoing::queue(&ctx, a_mail("sample:12@1", "lab@customer.example")).await?;
    let (post, seen) = server(Answer::Taken);
    let drained = outgoing::drain(&ctx, &post, Limits::default()).await?;
    // Once in many runs no letter went, and an index out of bounds said
    // nothing of why: the count says where the mail went instead.
    assert_eq!(
        (drained.sent, seen.lock().expect("letters").len()),
        (1, 1),
        "{drained:?}"
    );
    assert_eq!(
        seen.lock().expect("letters")[0].reply_to.as_deref(),
        Some("lab@acme.example")
    );
    assert_eq!(
        outgoing::shown(&ctx, Limits::default())
            .await?
            .reply_to
            .as_deref(),
        Some("lab@acme.example")
    );
    assert_eq!(
        outgoing::set_reply_to(&ctx, Some("  ".into()), None).await?,
        None,
        "emptied, none"
    );
    Ok(())
}

/// The workspace's Reply-To from before each company said its own stays the
/// first company's until that company says its own, and then gives way to it.
#[tokio::test]
async fn the_address_from_before_is_the_first_companys_until_it_says_its_own() -> Result<()> {
    let (_db, ctx) = ready().await?;
    ctx.platform()
        .await?
        .conn()
        .query(
            "UPDATE type::record('tenant', 'acme') SET reply_to = 'old@acme.example', version += 1",
        )
        .await?
        .check()?;
    outgoing::queue(&ctx, a_mail("sample:12@1", "lab@customer.example")).await?;
    let (post, seen) = server(Answer::Taken);
    outgoing::drain(&ctx, &post, Limits::default()).await?;
    assert_eq!(
        seen.lock().expect("letters")[0].reply_to.as_deref(),
        Some("old@acme.example"),
        "the address from before"
    );
    outgoing::set_reply_to(&ctx, Some("desk@acme.example".into()), None).await?;
    outgoing::set_reply_to(&ctx, None, None).await?;
    assert_eq!(
        outgoing::shown(&ctx, Limits::default()).await?.reply_to,
        None,
        "said and emptied, the address from before is gone too"
    );
    Ok(())
}

/// A `next_at` on a whole millisecond is due as soon as that millisecond has
/// started. `mail_due` ranges `next_ns`, the nanoseconds of that instant
/// (ADR 0043). Each pass pins `next_at` to the current millisecond and drains
/// at once.
#[tokio::test]
async fn a_mail_on_a_whole_millisecond_is_due() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let (post, _) = server(Answer::Never {
        recipient: false,
        why: "mail.refused 554".into(),
    });
    for i in 0..40 {
        let mail = outgoing::queue(
            &ctx,
            a_mail(&format!("sample:ms{i}@1"), "lab@customer.example"),
        )
        .await?
        .expect("queued");
        // Micros leave up to 999 nanoseconds, so the stored instant is not the
        // whole millisecond the index encodes as `…035Z`.
        let now = chrono::Utc::now();
        let stray = i64::from(now.timestamp_subsec_nanos() % 1_000_000);
        let at = now - chrono::Duration::nanoseconds(stray);
        ctx.handle()
            .conn()
            .query(
                "UPDATE type::record('mail', $id)
                 SET next_at = <datetime> $at, version += 1",
            )
            .bind(("id", mail.id.clone()))
            .bind((
                "at",
                at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            ))
            .await?
            .check()?;
        let pinned = outgoing::get(ctx.handle(), &mail.id).await?;
        assert_eq!(
            pinned.next_at.timestamp_subsec_nanos() % 1_000_000,
            0,
            "{i} next_at {} is not a whole millisecond",
            pinned.next_at
        );
        assert!(
            pinned.next_at <= chrono::Utc::now(),
            "{i} next_at {} is not due yet",
            pinned.next_at
        );
        let done = outgoing::drain(&ctx, &post, Limits::default()).await?;
        let after = outgoing::get(ctx.handle(), &mail.id).await?;
        assert_eq!(
            (after.state.as_str(), done.given_up, after.attempts),
            ("given_up", 1, 1),
            "{i} next_at {at} now {} done {done:?}",
            chrono::Utc::now()
        );
    }
    Ok(())
}
