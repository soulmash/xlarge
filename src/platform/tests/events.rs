//! Something happened, and whoever cares finds out later.
//!
//! The promises tried here: publishing never fails the work that caused it,
//! even when nobody is listening; a subscriber that fails leaves the event where
//! it is with a reason on it; it is asked again next pass; and after enough
//! tries it is set aside rather than retried for ever.
//!
//! One of these tests measures something that is *not* true — an event
//! published beside a write is not inside it — because that is the gap the
//! module doc names, and a gap nobody measures is a gap somebody stops
//! believing in.

use std::sync::atomic::{AtomicUsize, Ordering};

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::entitlement;
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::event::{self, Event, SubscriberDef, SubscriberResult};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::registry::{ActionDef, ActionKind, ActionResult, Registry};
use xlarge_platform::tenant::{self, NewTenant};

/// Per test, because `cargo test` runs these in parallel and a handler is a
/// plain function pointer that cannot capture.
///
/// **Per test really does mean per test.** A handler shared between two of them
/// counts both their work, and the test that reads the count fails for a reason
/// that is not in the product — which happened three times while these were
/// being written, each time reported as "the subscriber was asked nine times,
/// not five". A new test brings its own counter and its own handler, even when
/// an existing one looks like the thing it needs.
static HEARD: AtomicUsize = AtomicUsize::new(0);
static TRIED: AtomicUsize = AtomicUsize::new(0);

fn listens(_: Ctx, event: Event) -> SubscriberResult {
    Box::pin(async move {
        assert_eq!(event.name, "stock.received");
        HEARD.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })
}

fn carries_the_depth(ctx: Ctx, event: Event) -> SubscriberResult {
    Box::pin(async move {
        event::publish(
            ctx.handle(),
            "ledger.noted",
            serde_json::json!({ "from": event.id }),
        )
        .await?;
        Ok(())
    })
}

fn always_fails(_: Ctx, _: Event) -> SubscriberResult {
    Box::pin(async {
        TRIED.fetch_add(1, Ordering::SeqCst);
        Err(AppError::internal("ledger.not_ready"))
    })
}

fn subscriber(name: &'static str, handler: event::SubscriberHandler) -> SubscriberDef {
    SubscriberDef {
        name,
        event: "stock.received",
        summary: "For the test",
        handler,
    }
}

async fn ready(db: &Db, key: &str) -> Result<(Handle, Ctx)> {
    tenant::create(
        db,
        NewTenant {
            key: key.into(),
            name: key.into(),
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
            email: "owner@example.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    // The workspace bought the module the test's subscribers belong to. A
    // subscriber runs only where its module was granted — they are declared by
    // the build and paid for by the workspace, and for a phase nothing bridged
    // the two — so a test that does not grant it is testing the refusal.
    entitlement::grant(db, key, "ledger", None, None).await?;
    let ctx = Ctx::system(db, &Store::in_memory(), key).await?;
    Ok((handle, ctx))
}

#[tokio::test]
async fn an_event_with_no_subscriber_still_completes_the_flow() -> Result<()> {
    // Whether anybody cares is not the business of the module that raised it.
    // Refusing to publish until somebody subscribes would make adding a
    // subscriber a change to the module that raises the event, which is the
    // coupling this whole arrangement exists to avoid.
    let db = Db::in_memory().await?;
    let (handle, ctx) = ready(&db, "acme").await?;

    event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "lot": "L1" }),
    )
    .await?;
    assert_eq!(event::pending(&handle).await?.len(), 1);

    let pass = event::drain(&ctx, &handle, &[], "test").await?;
    assert_eq!(pass.unheard, 1, "an unheard event must still be dealt with");
    assert_eq!(pass.failed, 0, "nobody listening is not a failure");
    assert!(
        event::pending(&handle).await?.is_empty(),
        "an unheard event was left waiting for a listener that may never exist"
    );
    Ok(())
}

#[tokio::test]
async fn a_subscriber_hears_what_it_asked_for_and_nothing_else() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, ctx) = ready(&db, "beta").await?;
    HEARD.store(0, Ordering::SeqCst);

    event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "lot": "L1" }),
    )
    .await?;
    event::publish(&handle, "stock.issued", serde_json::json!({ "lot": "L1" })).await?;

    let pass = event::drain(
        &ctx,
        &handle,
        &[subscriber("ledger.posts", listens)],
        "test",
    )
    .await?;
    assert_eq!(
        HEARD.load(Ordering::SeqCst),
        1,
        "the subscriber heard the wrong number of events"
    );
    assert_eq!(pass.delivered, 1);
    assert_eq!(pass.unheard, 1, "the event nobody subscribed to");
    assert!(event::pending(&handle).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_subscriber_that_fails_leaves_the_event_with_its_reason_and_is_asked_again() -> Result<()>
{
    let db = Db::in_memory().await?;
    let (handle, ctx) = ready(&db, "gamma").await?;
    TRIED.store(0, Ordering::SeqCst);

    event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "lot": "L1" }),
    )
    .await?;
    let subscribers = [subscriber("ledger.posts", always_fails)];

    let pass = event::drain(&ctx, &handle, &subscribers, "test").await?;
    assert_eq!(pass.failed, 1);
    let waiting = event::pending(&handle).await?;
    assert_eq!(waiting.len(), 1, "a failed event must stay in the outbox");
    assert_eq!(waiting[0].attempts, 1);
    assert_eq!(
        waiting[0].last_error.as_deref(),
        Some("ledger.not_ready"),
        "a stuck event must say why, or nobody can fix it"
    );

    // Asked again next pass, rather than waiting for somebody to notice.
    event::drain(&ctx, &handle, &subscribers, "test").await?;
    assert_eq!(event::pending(&handle).await?[0].attempts, 2);

    // And set aside eventually, rather than retried for ever.
    for _ in 0..event::ATTEMPTS {
        event::drain(&ctx, &handle, &subscribers, "test").await?;
    }
    assert!(
        event::pending(&handle).await?.is_empty(),
        "an event that has failed {} times is still being retried",
        event::ATTEMPTS
    );
    let aside = event::set_aside(&handle).await?;
    assert_eq!(aside.len(), 1, "a set-aside event must still be findable");
    assert_eq!(aside[0].attempts, event::ATTEMPTS);
    assert!(
        TRIED.load(Ordering::SeqCst) as i64 == event::ATTEMPTS,
        "the subscriber was asked {} times, not {}",
        TRIED.load(Ordering::SeqCst),
        event::ATTEMPTS
    );
    Ok(())
}

/// A subscriber runs in its own task. The depth on the event has to go with
/// it, or the event it raises next looks like a person's and a script chain
/// starts again at one.
#[tokio::test]
async fn a_subscriber_keeps_the_depth_the_event_carried() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, ctx) = ready(&db, "depth").await?;
    event::as_script_depth(
        2,
        event::publish(
            &handle,
            "stock.received",
            serde_json::json!({ "lot": "L1" }),
        ),
    )
    .await?;
    event::drain(
        &ctx,
        &handle,
        &[subscriber("ledger.carry", carries_the_depth)],
        "test",
    )
    .await?;
    let again = event::pending(&handle).await?;
    assert_eq!(again.len(), 1, "{again:?}");
    assert_eq!(again[0].name, "ledger.noted");
    assert_eq!(again[0].script_depth, 2, "{again:?}");
    Ok(())
}

/// `statement()` is the path a module uses inside its own transaction. A
/// script that got there still has a depth, and the row has to say so.
#[tokio::test]
async fn an_event_inside_a_script_keeps_that_script_s_depth() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, _) = ready(&db, "inside").await?;
    handle
        .conn()
        .query("DEFINE TABLE OVERWRITE receipt SCHEMAFULL; DEFINE FIELD OVERWRITE lot ON receipt TYPE string;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    event::as_script_depth(2, async {
        handle
            .guarded(format!(
                "CREATE receipt:inside SET lot = $lot;\n{}",
                event::statement()
            ))
            .bind("lot", "L2")
            .bind("event_name", "stock.received")
            .bind("event_payload", serde_json::json!({ "lot": "L2" }))
            .bind("script_depth", i64::from(event::script_depth()))
            .run()
            .await
    })
    .await?;
    let waiting = event::pending(&handle).await?;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].script_depth, 2, "{waiting:?}");
    Ok(())
}

/// A books entry is not `event::statement()`. It used to leave `script_depth`
/// off the row, and the column's default of zero started the next script again.
#[tokio::test]
async fn a_books_entry_keeps_the_script_s_depth() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, _) = ready(&db, "booksdepth").await?;
    event::as_script_depth(2, async {
        handle
            .guarded(xlarge_platform::books::statement())
            .bind("books_document", "move:1")
            .bind("books_kind", "receipt")
            .bind("books_day", "2026-10-23")
            .bind("books_reference", "R1")
            .bind("books_partner", serde_json::Value::Null)
            .bind("books_amount", "1")
            .bind("books_vat", 0)
            .bind("books_other", 0)
            .bind("books_lines", serde_json::json!([]))
            .bind("books_account", serde_json::Value::Null)
            .bind("books_contra", serde_json::Value::Null)
            .run()
            .await
    })
    .await?;
    let waiting = event::pending(&handle).await?;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].name, "books.entry_due");
    assert_eq!(waiting[0].script_depth, 2, "{waiting:?}");
    Ok(())
}

#[tokio::test]
async fn an_event_published_beside_a_write_is_not_inside_it() -> Result<()> {
    // The gap the module doc names, measured rather than remembered.
    //
    // `publish` writes its row in its own statement, so a write and the event
    // that says it happened are two transactions and a process that dies
    // between them loses the event. A module that cannot afford that puts
    // `event::statement()` inside its own `Handle::guarded` body, and this is
    // the test that says which of the two it has.
    let db = Db::in_memory().await?;
    let (handle, _) = ready(&db, "delta").await?;
    handle
        .conn()
        .query("DEFINE TABLE OVERWRITE receipt SCHEMAFULL; DEFINE FIELD OVERWRITE lot ON receipt TYPE string;")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    // Beside: two statements, two transactions. Stopping after the first leaves
    // the row without its event.
    handle
        .conn()
        .query("CREATE receipt:beside SET lot = 'L1'")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    assert!(
        event::pending(&handle).await?.is_empty(),
        "nothing published the event, which is the point of this half"
    );

    // Inside: one statement, and the event cannot be separated from the row.
    handle
        .guarded(format!(
            "CREATE receipt:inside SET lot = $lot;\n{}",
            event::statement()
        ))
        .bind("lot", "L2")
        .bind("event_name", "stock.received")
        .bind("event_payload", serde_json::json!({ "lot": "L2" }))
        .bind("script_depth", i64::from(event::script_depth()))
        .run()
        .await?;
    let waiting = event::pending(&handle).await?;
    assert_eq!(waiting.len(), 1, "the event went in with the row");
    assert_eq!(waiting[0].name, "stock.received");
    Ok(())
}

/// An event written inside a transaction, first, on a workspace that has never
/// drained: the outbox still works afterwards.
///
/// `statement()` is the only outbox path that does not define the table first —
/// it cannot, because it goes inside somebody else's transaction. So on a
/// workspace where nothing has published yet, the first `CREATE _outbox` is the
/// one that brings the table into being, and SurrealDB brings it into being
/// **schemaless**. `DEFINE TABLE IF NOT EXISTS` then skips it for ever, and
/// `payload TYPE object FLEXIBLE` is not legal on a schemaless table, so every
/// later call fails and nothing in the product can repair it.
///
/// The test that measures the gap `statement()` exists to close reads `pending`
/// before its guarded write, which defines the table and hides this. This one
/// does not.
#[tokio::test]
async fn an_event_written_inside_a_transaction_first_does_not_brick_the_outbox() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, ctx) = ready(&db, "virgin").await?;
    handle
        .conn()
        .query(
            "DEFINE TABLE OVERWRITE receipt SCHEMAFULL; \
             DEFINE FIELD OVERWRITE lot ON receipt TYPE string;",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    // Nothing has touched the outbox. This is a module following the contract:
    // the event goes in with the row it is about.
    handle
        .guarded(format!(
            "CREATE receipt:first SET lot = $lot;\n{}",
            event::statement()
        ))
        .bind("lot", "L1")
        .bind("event_name", "stock.received")
        .bind("event_payload", serde_json::json!({ "lot": "L1" }))
        .bind("script_depth", i64::from(event::script_depth()))
        .run()
        .await?;

    // Everything the outbox is for still works.
    let waiting = event::pending(&handle).await?;
    assert_eq!(waiting.len(), 1, "the event went in with the row");
    assert_eq!(waiting[0].name, "stock.received");
    assert!(event::set_aside(&handle).await?.is_empty());
    event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "lot": "L2" }),
    )
    .await?;
    let pass = event::drain(&ctx, &handle, &[], "test").await?;
    assert_eq!(pass.unheard, 2, "both events were seen and dealt with");
    Ok(())
}

// A counter per test, and a handler per counter. A handler is a plain function
// pointer that cannot capture, so the count has to be a static — and `cargo
// test` runs these on several threads at once, so two tests sharing one static
// count each other's work. That is not a hypothetical: the first draft of the
// two tests below reused `always_fails` and one counter, and the older test
// three screens up started reporting nine attempts out of five.
static POSTED_ONCE: AtomicUsize = AtomicUsize::new(0);
static MAILED: AtomicUsize = AtomicUsize::new(0);
static POSTED_UNBOUGHT: AtomicUsize = AtomicUsize::new(0);

fn posts_once(_: Ctx, _: Event) -> SubscriberResult {
    Box::pin(async {
        POSTED_ONCE.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })
}

fn mail_is_down(_: Ctx, _: Event) -> SubscriberResult {
    Box::pin(async {
        MAILED.fetch_add(1, Ordering::SeqCst);
        Err(AppError::internal("mail.not_ready"))
    })
}

fn posts_unbought(_: Ctx, _: Event) -> SubscriberResult {
    Box::pin(async {
        POSTED_UNBOUGHT.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })
}

/// A subscriber that has already succeeded is never asked again.
///
/// Delivery used to be recorded per event. One receipt with a ledger posting
/// and a mail on it, and a mail server that is down, meant the whole event was
/// retried: the ledger posted the same receipt on every pass, five times,
/// before the event was set aside. Nothing in the contract told a subscriber it
/// had to be idempotent, and the first thing this carries is money.
#[tokio::test]
async fn a_subscriber_that_succeeded_is_not_asked_again_when_another_one_fails() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, ctx) = ready(&db, "echo").await?;

    let both = [
        subscriber("ledger.posts", posts_once),
        subscriber("ledger.mails", mail_is_down),
    ];
    event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "lot": "L1" }),
    )
    .await?;

    for pass in 1..=(event::ATTEMPTS as usize) {
        let result = event::drain(&ctx, &handle, &both, "test").await?;
        assert_eq!(result.failed, 1, "pass {pass}: the mail is still down");
    }
    assert_eq!(
        POSTED_ONCE.load(Ordering::SeqCst),
        1,
        "the ledger posted the receipt once; it used to post it once per attempt"
    );
    assert_eq!(
        MAILED.load(Ordering::SeqCst),
        event::ATTEMPTS as usize,
        "the one that is down is the one that is asked again"
    );

    // And the event is set aside rather than retried for ever — with the drain
    // saying so, because a pass that leaves work behind must not read as clean.
    let last = event::drain(&ctx, &handle, &both, "test").await?;
    assert_eq!(
        last.failed, 0,
        "nothing is asked again after the last attempt"
    );
    assert_eq!(last.abandoned, 1, "the pass says what it is leaving behind");
    assert_eq!(event::set_aside(&handle).await?.len(), 1);
    Ok(())
}

/// A subscriber of a module this workspace never bought does not run in it.
///
/// Subscribers come from the build and entitlements come from the workspace,
/// and for a phase nothing bridged the two: a workspace that bought products
/// and not stock still had stock's subscriber reading and writing its database
/// on every pass of the drain, with no way to switch it off short of a
/// different build.
#[tokio::test]
async fn a_subscriber_of_a_module_the_workspace_never_bought_does_not_run() -> Result<()> {
    let db = Db::in_memory().await?;
    // `ready` grants `ledger` and nothing else.
    let (handle, ctx) = ready(&db, "foxtrot").await?;

    event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "lot": "L1" }),
    )
    .await?;
    let pass = event::drain(
        &ctx,
        &handle,
        &[subscriber("stock.counts", posts_unbought)],
        "test",
    )
    .await?;

    assert_eq!(
        POSTED_UNBOUGHT.load(Ordering::SeqCst),
        0,
        "stock was never granted"
    );
    assert_eq!(
        pass.unheard, 1,
        "nobody this workspace may use was listening, which is not a failure"
    );
    assert_eq!(pass.failed, 0);
    Ok(())
}

static AFTERWARDS: AtomicUsize = AtomicUsize::new(0);

fn panics(_: Ctx, _: Event) -> SubscriberResult {
    Box::pin(async { panic!("a malformed payload and an unwrap") })
}

fn runs_afterwards(_: Ctx, _: Event) -> SubscriberResult {
    Box::pin(async {
        AFTERWARDS.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })
}

/// A subscriber that panics loses its own event, not the whole server.
///
/// The handler was awaited bare, so a panic unwound through `drain`, through
/// `Registry::call`, through `jobs::tick` and out of the spawned loop the
/// scheduler lives in — whose `JoinHandle` is dropped, so nothing noticed. One
/// `unwrap()` on a malformed payload and the outbox was never drained again,
/// no alert rule was ever evaluated again, and the only sign was a line on
/// stderr. A restart bought exactly one more pass.
///
/// Worse than stopping: the panicking event was never marked failed, so its
/// attempt count stayed at zero and it would have been retried for ever — the
/// one failure `ATTEMPTS` says cannot happen.
#[tokio::test]
async fn a_subscriber_that_panics_is_a_failed_event_and_not_a_stopped_server() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, ctx) = ready(&db, "golf").await?;

    let both = [
        subscriber("ledger.explodes", panics),
        subscriber("ledger.carries_on", runs_afterwards),
    ];
    event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "lot": "L1" }),
    )
    .await?;

    // The pass finishes rather than unwinding out of whatever called it.
    let pass = event::drain(&ctx, &handle, &both, "test").await?;
    assert_eq!(pass.failed, 1, "the event failed; the drain did not");
    assert_eq!(
        AFTERWARDS.load(Ordering::SeqCst),
        1,
        "the subscriber after the panicking one still ran"
    );

    // And the attempt was counted, so this event is set aside eventually
    // rather than retried until the end of time.
    let waiting = event::pending(&handle).await?;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].attempts, 1, "a panic counts as an attempt");
    assert_eq!(
        waiting[0].last_error.as_deref(),
        Some("event.subscriber_panicked"),
        "and whoever reads the stuck row is told what happened"
    );
    Ok(())
}

fn stays_owed(_: Ctx, _: Event) -> SubscriberResult {
    Box::pin(async { Err(AppError::internal("ledger.not_ready")) })
}

/// A payload the outbox cannot hold is refused before anything is written.
///
/// The column is `TYPE object FLEXIBLE`, so a string, a number, an array or
/// null is refused — and was refused *late*, by the database, as a
/// `db.unexpected` carrying a SurrealDB sentence. Beside a write that is merely
/// slower; inside a module's own `Handle::guarded` body, which is where the
/// contract tells a module to put an event it cannot afford to lose, the same
/// refusal rolls **the caller's write** back. The doc above `publish` promises
/// it never fails the caller's work.
#[tokio::test]
async fn an_event_payload_the_outbox_cannot_hold_is_refused_before_it_is_written() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, _) = ready(&db, "hotel").await?;

    for not_an_object in [
        serde_json::json!("a string"),
        serde_json::json!(42),
        serde_json::json!(["a", "list"]),
        serde_json::json!(null),
    ] {
        let refused = event::publish(&handle, "stock.received", not_an_object.clone())
            .await
            .expect_err("only an object fits the column");
        assert_eq!(
            refused.code, "event.payload_not_an_object",
            "{not_an_object} was refused as {refused:?} rather than by name"
        );
        assert_eq!(refused.field.as_deref(), Some("payload"));
    }

    // And nothing was written on the way to finding that out.
    assert!(event::pending(&handle).await?.is_empty());
    event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "lot": "L1" }),
    )
    .await?;
    assert_eq!(event::pending(&handle).await?.len(), 1);
    Ok(())
}

/// A pass says how far behind the workspace is, not how much of it this pass
/// happened to look at.
///
/// `pending` takes a page. A failing event keeps its `at`, so a wall of them
/// sits at the head of that page until each has burned its attempts, and
/// everything raised behind them waits — with no number anywhere saying how
/// much everything was.
#[tokio::test]
async fn a_pass_says_how_much_the_outbox_still_owes_rather_than_how_much_it_saw() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, ctx) = ready(&db, "india").await?;

    for n in 0..3 {
        event::publish(&handle, "stock.received", serde_json::json!({ "lot": n })).await?;
    }
    assert_eq!(event::depth(&handle).await?, 3);

    // Nobody is listening, so all three are dealt with and nothing is owed.
    let pass = event::drain(&ctx, &handle, &[], "test").await?;
    assert_eq!(pass.unheard, 3);
    assert_eq!(pass.waiting, 0, "the outbox is empty and the pass says so");

    // One that fails stays owed, and the pass says that too.
    event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "lot": "late" }),
    )
    .await?;
    let pass = event::drain(
        &ctx,
        &handle,
        &[subscriber("ledger.posts", stays_owed)],
        "test",
    )
    .await?;
    assert_eq!(pass.failed, 1);
    assert_eq!(pass.waiting, 1, "one event is still owed after this pass");
    Ok(())
}

static FIRST_RUNNER: AtomicUsize = AtomicUsize::new(0);

fn slow_enough_to_overlap(_: Ctx, _: Event) -> SubscriberResult {
    Box::pin(async {
        FIRST_RUNNER.fetch_add(1, Ordering::SeqCst);
        Ok(())
    })
}

/// An event one drain is holding is not delivered by another.
///
/// `drain` used to claim nothing: it selected the waiting rows, ran the
/// handlers, and only then wrote `delivered_at`. Two passes overlapping meant
/// one receipt posted to the ledger twice — and `events.drain` is a registered
/// action, so the second pass needs no second server, only an owner or an agent
/// pressing something while the scheduled one is running.
///
/// Measured by holding the lease rather than by racing two drains, on purpose.
/// An in-memory database is not an oracle for concurrency — it misses about one
/// collision in fifty — so a racing test would be green most of the time, which
/// is worse than no test. This asks the question the lease answers: while one
/// runner holds an event, what does another runner see?
#[tokio::test]
async fn an_event_one_drain_is_holding_is_not_delivered_by_another() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, ctx) = ready(&db, "juliett").await?;
    let listening = [subscriber("ledger.posts", slow_enough_to_overlap)];

    event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "lot": "L1" }),
    )
    .await?;

    // One runner takes it and is still working: the row carries its lease.
    handle
        .conn()
        .query("UPDATE _outbox SET claimed_by = 'first', claimed_until = time::now() + 5m")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    let second = event::drain(&ctx, &handle, &listening, "second").await?;
    assert_eq!(
        FIRST_RUNNER.load(Ordering::SeqCst),
        0,
        "a second drain delivered an event the first one was holding"
    );
    assert_eq!(second.delivered, 0);
    assert_eq!(second.unheard, 0);
    // Still owed: a claim is not a delivery. `waiting` answers "how far behind
    // is this workspace", and an event somebody is in the middle of delivering
    // has not happened yet.
    assert_eq!(second.waiting, 1);

    // And a lease that has run out is not a lock. A server killed mid-pass must
    // not hold its events until somebody notices.
    handle
        .conn()
        .query("UPDATE _outbox SET claimed_until = time::now() - 1m")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;

    let third = event::drain(&ctx, &handle, &listening, "third").await?;
    assert_eq!(third.delivered, 1, "an abandoned lease is taken over");
    assert_eq!(FIRST_RUNNER.load(Ordering::SeqCst), 1);
    Ok(())
}

/// The shape of the server's `events.drain` action, which is the scheduler's
/// other write (`src/apps/server/src/modules.rs`, `drain_events`): a pass over
/// the outbox, every fifteen seconds, in every served workspace. The three
/// lines that matter are the same three, because a workspace where nobody works
/// must not collect a chain entry for each of them.
fn drains(ctx: Ctx, _input: serde_json::Value) -> ActionResult {
    Box::pin(async move {
        let pass = event::drain(&ctx, ctx.handle(), &[], "test").await?;
        let answer = serde_json::json!({
            "delivered": pass.delivered,
            "unheard": pass.unheard,
            "failed": pass.failed,
            "abandoned": pass.abandoned,
        });
        if pass.delivered == 0 && pass.unheard == 0 && pass.failed == 0 {
            return Ok(xlarge_platform::registry::unchanged(answer));
        }
        Ok(answer)
    })
}

fn drain_registry() -> Registry {
    let mut registry = Registry::new();
    registry
        .add([ActionDef {
            name: "events.drain",
            permission: "platform.admin",
            kind: ActionKind::Write,
            confirm: false,
            script_safe: false,
            summary: "Hand every waiting event to whoever subscribed",
            personal: &[],
            handler: drains,
        }])
        .expect("one name");
    registry
}

/// The record ids of one workspace's audit entries, oldest first.
async fn entries(ctx: &Ctx) -> Result<Vec<String>> {
    let mut response = ctx
        .handle()
        .conn()
        .query("SELECT VALUE record::id(id) FROM audit ORDER BY seq ASC")
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

/// Draining an empty outbox changed nothing, so the chain says nothing.
///
/// An hour of the scheduler — 240 passes at fifteen seconds — over a workspace
/// on a weekend. Each pass used to be an `ActionKind::Write` with no way to say
/// it had found nothing, so each one appended a hash-linked entry saying
/// "delivered 0, unheard 0, failed 0": about 5,760 a day, for ever, in a
/// workspace where nobody had done anything.
#[tokio::test]
async fn an_hour_of_draining_an_empty_outbox_leaves_the_chain_empty() -> Result<()> {
    let db = Db::in_memory().await?;
    let (handle, ctx) = ready(&db, "kilo").await?;
    let doors = drain_registry();

    for _ in 0..240 {
        let answer = doors
            .call(&ctx, "events.drain", serde_json::json!({}))
            .await?;
        assert_eq!(answer["delivered"], 0);
        assert_eq!(answer["unchanged"], true);
    }
    assert_eq!(
        entries(&ctx).await?.len(),
        0,
        "an empty outbox, drained all day, is not the day's work"
    );

    // One event, and the pass that deals with it is a write like any other.
    event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "lot": "L1" }),
    )
    .await?;
    let answer = doors
        .call(&ctx, "events.drain", serde_json::json!({}))
        .await?;
    assert_eq!(answer["unheard"], 1, "it was dealt with");
    assert_eq!(
        answer.get("unchanged"),
        None,
        "a pass that settled an event changed something"
    );
    assert_eq!(
        entries(&ctx).await?.len(),
        1,
        "the chain has to say the machine dealt with it"
    );
    Ok(())
}
