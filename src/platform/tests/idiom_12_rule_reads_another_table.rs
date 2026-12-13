//! Idiom 12: a rule that reads another table, at write time, inside the write's
//! own transaction.
//!
//! This is the shape the product's headline rules actually need, and the one
//! kind of rule a field `ASSERT` cannot express. An `ASSERT` only ever sees
//! `$value`, so it can check a number but never a sum. Stock availability is a
//! sum over an append-only move ledger. A lot's expiry is a date on the lot the
//! move names. The calibration lock is a date on another module's row. All
//! three are the same mechanism: at the moment of the write, read somewhere
//! else, and refuse.
//!
//! The mechanism is a `DEFINE EVENT ... WHEN $event = "CREATE"` whose body
//! reads other tables and `THROW`s. The event runs inside the writer's
//! transaction, it sees rows written earlier in that same transaction that
//! nobody else can see yet, and its `THROW` rolls the whole transaction back —
//! rows in other tables included.
//!
//! **Why this is an event and not a computed view.** The same guard can be
//! written as `DEFINE TABLE availability AS SELECT ... FROM stock_move`, and on
//! SurrealDB 3.3.0 that form did not survive a takeout. The export wrote tables
//! in alphabetical order, so `availability` was defined before `stock_move`
//! existed; its `DEFINE` failed on restore, the `INSERT` that followed created
//! `availability` as an ordinary table, and the figure it held was frozen at
//! whatever it was on the day of the backup. 3.3.4 writes a view after the
//! tables it reads (spec 137), and the last test in this file restores a tenant
//! with both forms: the event still refuses, and the view now follows the
//! ledger. The event stays the idiom: it refuses inside the write's own
//! transaction, and a view is a figure.
//!
//! **What the race taught.** Reading the ledger inside the transaction is not
//! by itself enough, in either form:
//!
//! | form | two writers, one unit, 20 rounds |
//! |---|---|
//! | event that only sums the ledger | both won 20/20, ledger left at -1 |
//! | `guarded("LET $available = …; IF … THROW; CREATE …")` | both won 20/20, ledger left at -1 |
//! | event that also writes the on-hand row | one won 20/20, ledger left at 0 |
//!
//! Both windowed (`SLEEP` inside the body) and unwindowed, all three. The
//! reason is that SurrealDB detects a conflict between two transactions when
//! they *write* the same key, not when one reads what the other wrote. Two
//! writers creating two different ledger rows write no key in common, so both
//! commit on top of the same snapshot and the sum each of them checked was
//! never true at the same time.
//!
//! So the idiom has two halves and needs both: the event is what makes the rule
//! true, and the one on-hand row the event writes is what makes two writers
//! meet. That row is also the cheap read for a screen, but its job here is to
//! be the single key every move for one lot in one location must touch.

use xlarge_platform::AppError;
use xlarge_platform::db::{Committed, Db, Handle, TenantId};
use xlarge_platform::error::Result;

/// The refusal a guarded write came back with. `Committed` is not printable, so
/// this stands in for `expect_err`.
fn refusal(result: Result<Committed>, why: &str) -> AppError {
    match result {
        Ok(_) => panic!("{why}"),
        Err(err) => err,
    }
}

/// The stock module in miniature: a ledger nobody can edit, a guard that reads
/// three other tables, and the one row that guard writes.
///
/// A move is one signed line at one location, so a transfer is two lines in one
/// transaction — which is also how this file gets to prove that a refusal on the
/// second line takes the first one with it.
const SCHEMA: &str = r#"
DEFINE TABLE location SCHEMAFULL;
DEFINE FIELD code ON location TYPE string;
-- Whether stock that arrives here is issued to work, and so may not be expired.
DEFINE FIELD issues_to_work ON location TYPE bool DEFAULT false;

DEFINE TABLE lot SCHEMAFULL;
DEFINE FIELD code ON lot TYPE string;
DEFINE FIELD expires_on ON lot TYPE datetime;

-- A document in a third table, here only to be rolled back with the rest.
DEFINE TABLE picking SCHEMAFULL;
DEFINE FIELD reference ON picking TYPE string;

DEFINE TABLE stock_move SCHEMAFULL;
DEFINE FIELD lot ON stock_move TYPE record<lot>;
DEFINE FIELD location ON stock_move TYPE record<location>;
DEFINE FIELD qty ON stock_move TYPE number;

-- One row per lot and location. Written by the guard, never by a caller.
DEFINE TABLE stock_on_hand SCHEMALESS;

-- The ledger is append-only, or the guard is decoration: anybody who could
-- edit a posted line could put the balance anywhere. Idiom 3 owns this rule;
-- it is here because this one leans on it.
DEFINE EVENT stock_move_append_only ON TABLE stock_move
    WHEN $event = "UPDATE" OR $event = "DELETE"
    THEN { THROW '{"code":"stock.move_immutable"}' };

DEFINE EVENT stock_move_guard ON TABLE stock_move
    WHEN $event = "CREATE"
    THEN {
        -- The sum includes the row being written: the event runs after the
        -- write, inside its transaction.
        LET $balance = (SELECT math::sum(qty) AS q FROM stock_move
                        WHERE lot = $after.lot AND location = $after.location
                        GROUP ALL)[0].q ?? 0;
        IF $balance < 0 {
            THROW '{"code":"stock.would_go_negative"}'
        };
        -- A dereference, not a sum: the date lives on the lot's own row and the
        -- exemption lives on the destination's.
        IF $after.qty > 0
            AND $after.location.issues_to_work
            AND $after.lot.expires_on < time::now() {
            THROW '{"code":"stock.lot_expired"}'
        };
        -- The figure a screen reads, and the key two writers collide on.
        UPSERT type::record('stock_on_hand', [$after.lot, $after.location])
            SET qty = $balance;
    };
"#;

const SEED: &str = r#"
CREATE location:stock SET code = 'STOCK';
CREATE location:line SET code = 'LINE', issues_to_work = true;
CREATE location:scrap SET code = 'SCRAP';
CREATE lot:fresh SET code = 'FRESH', expires_on = d'2099-01-01T00:00:00Z';
CREATE lot:stale SET code = 'STALE', expires_on = d'2020-01-01T00:00:00Z';
"#;

/// A tenant of its own, schema applied and seeded. The `Db` comes back because
/// dropping it closes the in-memory datastore under the handle.
async fn fresh(name: &str) -> Result<(Db, Handle)> {
    let db = Db::in_memory().await?;
    let t = db.tenant(&TenantId::parse(name)?).await?;
    t.conn().query(SCHEMA).await?.check()?;
    t.conn().query(SEED).await?.check()?;
    Ok((db, t))
}

/// What the ledger says is at one location, counted from the ledger itself
/// rather than from the row the guard keeps, so the two can be compared.
async fn ledger(t: &Handle, lot: &str, location: &str) -> Result<f64> {
    // As JSON, because a sum of whole numbers comes back a whole number and a
    // sum that has been through the guard's row comes back a float.
    let sum: Option<serde_json::Value> = t
        .conn()
        .query(
            "RETURN (SELECT math::sum(qty) AS q FROM stock_move
                     WHERE lot = type::record('lot', $lot)
                       AND location = type::record('location', $location)
                     GROUP ALL)[0].q",
        )
        .bind(("lot", lot.to_string()))
        .bind(("location", location.to_string()))
        .await?
        .take(0)?;
    Ok(sum.and_then(|v| v.as_f64()).unwrap_or(0.0))
}

/// What the guard's own row says.
async fn on_hand(t: &Handle, lot: &str, location: &str) -> Result<Option<f64>> {
    let qty: Option<serde_json::Value> = t
        .conn()
        .query(
            "RETURN type::record('stock_on_hand',
                 [type::record('lot', $lot), type::record('location', $location)]).qty",
        )
        .bind(("lot", lot.to_string()))
        .bind(("location", location.to_string()))
        .await?
        .take(0)?;
    Ok(qty.and_then(|v| v.as_f64()))
}

async fn rows(t: &Handle, table: &str) -> Result<usize> {
    let rows: Vec<serde_json::Value> = t
        .conn()
        .query(format!("SELECT * FROM {table}"))
        .await?
        .take(0)?;
    Ok(rows.len())
}

/// A move that would take a location below zero is refused by a sum over the
/// ledger, read at the moment of the write, and nothing it was written with
/// survives: not the other line of the same transfer, not the picking document
/// in a third table.
///
/// This is availability. It cannot be a field rule, because a field rule sees
/// one value and availability is a sum. It cannot be a check the caller does
/// first, because between the check and the write somebody else writes.
#[tokio::test]
async fn a_write_is_refused_by_an_aggregate_over_another_table_at_write_time() -> Result<()> {
    let (_db, t) = fresh("acme").await?;

    // Two units received into stock.
    t.guarded("CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = 2")
        .run()
        .await?;
    assert_eq!(ledger(&t, "fresh", "stock").await?, 2.0);
    assert_eq!(on_hand(&t, "fresh", "stock").await?, Some(2.0));

    // A transfer of three, which stock cannot cover. The picking document and
    // the receiving line are both written before the guard ever sees the line
    // that breaks the rule.
    let refused = t
        .guarded(
            "CREATE picking SET reference = 'P-1';
             CREATE stock_move SET lot = lot:fresh, location = location:line, qty = 3;
             CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = -3;",
        )
        .run()
        .await;
    assert!(
        refused.is_err(),
        "a transfer of three out of a location holding two must be refused"
    );

    // Nothing written. Not the move, not the half of it that was legal, not the
    // document in the third table.
    assert_eq!(
        rows(&t, "picking").await?,
        0,
        "the refusal must roll back other tables too"
    );
    assert_eq!(
        rows(&t, "stock_move").await?,
        1,
        "only the receipt survives; neither line of the refused transfer does"
    );
    assert_eq!(ledger(&t, "fresh", "stock").await?, 2.0);
    assert_eq!(ledger(&t, "fresh", "line").await?, 0.0);
    assert_eq!(
        on_hand(&t, "fresh", "line").await?,
        None,
        "the guard's own row must roll back with everything else"
    );

    // The code the rule throws is the contract, so it needs no second mapping.
    let err = refusal(
        t.guarded("CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = -9")
            .run()
            .await,
        "an overdraw must be refused",
    );
    assert_eq!(err.code, "stock.would_go_negative");

    // The rule lives in the database, not in `guarded`. A caller who writes a
    // plain statement is refused by the same event.
    let bare = t
        .conn()
        .query("CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = -9")
        .await?
        .check();
    assert!(
        bare.is_err(),
        "the guard must hold for a write that did not come through guarded()"
    );

    // And a rule that refuses everything is not a rule. The transfer stock can
    // cover goes through, and both figures move.
    t.guarded(
        "CREATE picking SET reference = 'P-2';
         CREATE stock_move SET lot = lot:fresh, location = location:line, qty = 2;
         CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = -2;",
    )
    .run()
    .await?;
    assert_eq!(ledger(&t, "fresh", "stock").await?, 0.0);
    assert_eq!(ledger(&t, "fresh", "line").await?, 2.0);
    assert_eq!(on_hand(&t, "fresh", "stock").await?, Some(0.0));
    assert_eq!(on_hand(&t, "fresh", "line").await?, Some(2.0));
    assert_eq!(rows(&t, "picking").await?, 1);

    // The ledger the sum is taken over cannot be edited afterwards.
    let edited = t
        .conn()
        .query("UPDATE stock_move SET qty = 999")
        .await?
        .check();
    assert!(
        edited.is_err(),
        "a sum is only a rule if the rows under it cannot be changed"
    );
    Ok(())
}

/// An expired lot cannot be moved to a location that issues it to work, and the
/// same lot can be scrapped by the same caller in the same breath.
///
/// Two tables are read to decide one write: the date is on the lot's row, the
/// exemption is on the destination's. Neither is on the move. That is the
/// point — a rule that reads the row the write *names* rather than the row the
/// write *is*, and a permission that belongs to where the stock is going rather
/// than to who is asking. Nothing in this test changes who is asking, because
/// nothing in the rule can see it.
#[tokio::test]
async fn a_write_is_refused_by_a_dereference_of_another_tables_row() -> Result<()> {
    let (_db, t) = fresh("acme").await?;

    // Five units of an expired lot, sitting in plain stock. Holding it is fine;
    // where it may go next is the question.
    t.guarded("CREATE stock_move SET lot = lot:stale, location = location:stock, qty = 5")
        .run()
        .await?;

    let refused = t
        .guarded(
            "CREATE picking SET reference = 'P-1';
             CREATE stock_move SET lot = lot:stale, location = location:line, qty = 1;
             CREATE stock_move SET lot = lot:stale, location = location:stock, qty = -1;",
        )
        .run()
        .await;
    assert!(
        refused.is_err(),
        "an expired lot must not reach a location that issues it to work"
    );
    assert_eq!(rows(&t, "picking").await?, 0);
    assert_eq!(
        ledger(&t, "stale", "stock").await?,
        5.0,
        "the refused issue must leave the stock where it was"
    );
    assert_eq!(ledger(&t, "stale", "line").await?, 0.0);

    // The same refusal, as the only statement, so the code reaches the caller.
    let err = refusal(
        t.guarded("CREATE stock_move SET lot = lot:stale, location = location:line, qty = 1")
            .run()
            .await,
        "an expired lot must be refused at a work location",
    );
    assert_eq!(err.code, "stock.lot_expired");

    // Scrapping it is allowed. Same lot, same caller, same date: only the
    // destination is different, and the destination is what the rule reads.
    t.guarded(
        "CREATE stock_move SET lot = lot:stale, location = location:scrap, qty = 5;
         CREATE stock_move SET lot = lot:stale, location = location:stock, qty = -5;",
    )
    .run()
    .await?;
    assert_eq!(ledger(&t, "stale", "scrap").await?, 5.0);
    assert_eq!(ledger(&t, "stale", "stock").await?, 0.0);

    // And a lot that has not expired reaches the work location it was refused
    // for, so the rule is about the date and not about the location alone.
    t.guarded(
        "CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = 1;
         CREATE stock_move SET lot = lot:fresh, location = location:line, qty = 1;
         CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = -1;",
    )
    .run()
    .await?;
    assert_eq!(ledger(&t, "fresh", "line").await?, 1.0);
    Ok(())
}

/// Two people take the last unit at the same moment. One of them must be told
/// no.
///
/// This is the test the rest of the file exists for. A rule that reads another
/// table is only a rule if it is still true when two writers are inside it at
/// once, and the first two shapes of this guard were not: both writers read the
/// same snapshot, both found one unit, and the ledger ended at -1 in twenty
/// rounds out of twenty. See the table at the top of this file.
///
/// What holds is the guard writing the on-hand row. Two moves for the same lot
/// at the same location then write the same key, SurrealDB refuses the second
/// commit, and exactly one of them books the unit. Moves for different lots
/// write different keys and do not wait for each other, which the last part of
/// this test checks: a guard that serialised the whole tenant would pass every
/// assertion above it and be useless.
///
/// Multi-threaded on purpose, and run with and without a pause inside the
/// transaction, because both of those were measured to matter. With the guard
/// deliberately broken: on the default single-threaded `#[tokio::test]` the two
/// writers only interleave where they await, and the unwindowed half passed
/// twenty rounds out of twenty — a clean score for a guard that does not work.
/// The windowed half caught it, and on eight worker threads both halves caught
/// it in the first round. So neither the attribute nor the second window is
/// decoration.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn only_one_of_two_writers_can_take_the_last_unit() -> Result<()> {
    // Both with and without a pause inside the transaction. A window can be
    // what makes a race appear, and it can equally be what hides one, so
    // neither setting is allowed to be the only one that was tried.
    for window in [false, true] {
        for round in 0..20 {
            let (_db, t) = fresh(&format!("acme{round}")).await?;
            t.guarded("CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = 1")
                .run()
                .await?;

            let body = if window {
                "SLEEP 15ms;
                 CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = -1"
            } else {
                "CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = -1"
            };

            let mut tasks = Vec::new();
            for _ in 0..2 {
                // A session each. Two writers sharing one session are queued by
                // the driver and never actually collide.
                let own = t.own_session().await?;
                tasks.push(tokio::spawn(async move {
                    own.guarded(body).run().await.map(|_| ())
                }));
            }
            let mut booked = 0;
            for task in tasks {
                if task.await.expect("a writer panicked").is_ok() {
                    booked += 1;
                }
            }

            assert_eq!(
                booked, 1,
                "window={window} round={round}: exactly one writer may book the last unit, \
                 and a rule that refuses both is not a rule either"
            );
            assert_eq!(
                ledger(&t, "fresh", "stock").await?,
                0.0,
                "window={window} round={round}: the ledger must not go below zero"
            );
            assert_eq!(on_hand(&t, "fresh", "stock").await?, Some(0.0));
            assert_eq!(rows(&t, "stock_move").await?, 2);
        }
    }

    // The loser is not merely unlucky: when it comes back on a quiet database
    // the rule refuses it on its own terms.
    let (_db, t) = fresh("again").await?;
    t.guarded("CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = 1")
        .run()
        .await?;
    t.guarded("CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = -1")
        .run()
        .await?;
    let err = refusal(
        t.guarded("CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = -1")
            .run()
            .await,
        "the second unit was never there",
    );
    assert_eq!(err.code, "stock.would_go_negative");

    // Different lots do not queue behind each other.
    for round in 0..20 {
        let (_db, t) = fresh(&format!("wide{round}")).await?;
        t.guarded(
            "CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = 1;
             CREATE stock_move SET lot = lot:stale, location = location:stock, qty = 1;",
        )
        .run()
        .await?;

        let mut tasks = Vec::new();
        for lot in ["fresh", "stale"] {
            let own = t.own_session().await?;
            tasks.push(tokio::spawn(async move {
                own.guarded(
                    "CREATE stock_move SET lot = type::record('lot', $lot),
                                           location = location:stock, qty = -1",
                )
                .bind("lot", lot)
                .run()
                .await
                .map(|_| ())
            }));
        }
        let mut booked = 0;
        for task in tasks {
            if task.await.expect("a writer panicked").is_ok() {
                booked += 1;
            }
        }
        assert_eq!(
            booked, 2,
            "round={round}: two lots are two keys, and neither writer waits for the other"
        );
    }
    Ok(())
}

/// The guard still refuses after the tenant has been taken out and put back.
///
/// A rule that disappears on restore is worse than no rule, because nobody
/// looks again. On SurrealDB 3.3.0 the computed-view form of exactly this
/// guard did disappear: an export wrote tables in alphabetical order, so
/// `availability` was defined before `stock_move` existed, its `DEFINE`
/// failed, and the `INSERT` on the next line recreated it as an ordinary table
/// holding the day's figure forever. 3.3.4 writes a view after the tables it
/// reads (spec 137), so both forms now come back; this test restores a tenant
/// that has both, and the event refuses an overdraw of a hundred either way.
/// The event stays the idiom: a restore of this product replaces whatever
/// definitions a takeout carried with the build's own, and a view is not a
/// guard, it is a figure.
#[tokio::test]
async fn the_guard_survives_a_takeout_and_so_does_a_computed_view() -> Result<()> {
    let (_db, t) = fresh("acme").await?;
    // The form this file argues against, alongside the one it argues for.
    t.conn()
        .query(
            "DEFINE TABLE availability AS
                 SELECT lot, location, math::sum(qty) AS qty
                 FROM stock_move GROUP BY lot, location;",
        )
        .await?
        .check()?;
    t.guarded("CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = 1")
        .run()
        .await?;

    let mut stream = t.conn().export(()).await?;
    let mut dump = Vec::new();
    while let Some(chunk) = futures::StreamExt::next(&mut stream).await {
        dump.extend_from_slice(&chunk?);
    }
    let dump = String::from_utf8(dump).expect("the export is text");
    assert!(
        dump.find("DEFINE TABLE availability").expect("the view")
            > dump.find("DEFINE TABLE stock_move").expect("the ledger"),
        "the export writes a view after the table it reads (3.3.4; 3.3.0 wrote it first)"
    );

    // Put it back the way a restore does: replay what the export produced.
    let restored_db = Db::in_memory().await?;
    let r = restored_db.tenant(&TenantId::parse("restored")?).await?;
    r.conn().query(dump).await?;

    // The event came back and still refuses.
    let err = refusal(
        r.guarded("CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = -100")
            .run()
            .await,
        "the guard must survive a restore",
    );
    assert_eq!(err.code, "stock.would_go_negative");
    assert_eq!(ledger(&r, "fresh", "stock").await?, 1.0);

    // The view came back as a view, and its figure follows the ledger.
    let info: Option<serde_json::Value> = r.conn().query("INFO FOR DB").await?.take(0)?;
    let definition = info.expect("INFO FOR DB")["tables"]["availability"]
        .as_str()
        .expect("availability is still defined")
        .to_string();
    assert!(
        definition.contains("SELECT"),
        "the view kept its definition on restore: {definition}"
    );
    r.guarded("CREATE stock_move SET lot = lot:fresh, location = location:stock, qty = 10")
        .run()
        .await?;
    let frozen: Option<serde_json::Value> = r
        .conn()
        .query("RETURN availability:[lot:fresh, location:stock].qty")
        .await?
        .take(0)?;
    assert_eq!(
        frozen.and_then(|v| v.as_f64()),
        Some(11.0),
        "the restored view follows the ledger"
    );
    // The row the event keeps did follow.
    assert_eq!(on_hand(&r, "fresh", "stock").await?, Some(11.0));
    Ok(())
}
