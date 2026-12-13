//! Acceptance, its order and its down-payment intent are one resumable result.

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

use rust_decimal::Decimal;
use serde_json::Value;
use xlarge_module_sales::model::{At, NewLine, NewQuote, Quote};
use xlarge_module_sales::{actions, orders, prepay};
use xlarge_platform::context::Ctx;
use xlarge_platform::error::{AppError, Result};

use super::rules::{World, ready};

static GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static FAKE: Fake = Fake {
    mode: AtomicU8::new(0),
    requests: Mutex::new(Vec::new()),
};

struct Fake {
    mode: AtomicU8,
    requests: Mutex<Vec<String>>,
}

impl Fake {
    fn reset(&self, mode: u8) {
        self.mode.store(mode, Ordering::SeqCst);
        self.requests.lock().expect("requests").clear();
    }

    fn request(&self, key: &str) {
        let mut requests = self.requests.lock().expect("requests");
        if !requests.iter().any(|seen| seen == key) {
            requests.push(key.to_string());
        }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("requests").clone()
    }
}

impl prepay::Take for Fake {
    fn take<'a>(
        &'a self,
        _ctx: &'a Ctx,
        _order: &'a str,
        amount_minor: i64,
        currency: &'a str,
        idempotency_key: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        assert_eq!(amount_minor, 3_600);
        assert_eq!(currency, "TRY");
        Box::pin(async move {
            match self.mode.load(Ordering::SeqCst) {
                1 => Err(AppError::new("test.payment_failed_before_call")),
                2 => {
                    self.request(idempotency_key);
                    Err(AppError::new("test.payment_failed_after_call"))
                }
                _ => {
                    self.request(idempotency_key);
                    Ok(())
                }
            }
        })
    }
}

async fn sent_quote(world: &World) -> Result<Quote> {
    let quote = actions::create(
        &world.ctx,
        NewQuote {
            partner: world.customer.clone(),
            currency: None,
            valid_until: Some("2026-10-31".to_string()),
            note: None,
            prepayment_percent: Some(30),
        },
    )
    .await?;
    actions::add_line(
        &world.ctx,
        NewLine {
            id: quote.row.id.clone(),
            version: None,
            panel: None,
            product: Some("VISIT".to_string()),
            variant: None,
            description: None,
            qty: Decimal::ONE,
            unit: None,
            unit_price: Some(Decimal::from(100)),
            discount: None,
            vat_code: Some("KDV20".to_string()),
        },
    )
    .await?;
    let quote = actions::get(&world.handle, &quote.row.id).await?;
    actions::send(&world.ctx, at(&quote)).await
}

fn at(quote: &Quote) -> At {
    At {
        id: quote.row.id.clone(),
        version: quote.row.version,
    }
}

async fn intent(world: &World) -> Result<Value> {
    let mut response = world
        .handle
        .conn()
        .query(
            "SELECT record::id(id) AS id, record::id(`order`) AS `order`,
                    accepted_version, key, amount_minor, currency, state
             FROM sales_payment_intent",
        )
        .await?;
    let rows: Vec<Value> = response.take(0)?;
    assert_eq!(rows.len(), 1, "one durable intent");
    Ok(rows[0].clone())
}

async fn acceptance_events(world: &World) -> Result<usize> {
    let mut response = world
        .handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM _outbox WHERE name = $name")
        .bind(("name", actions::ACCEPTED))
        .await?;
    let rows: Vec<String> = response.take(0)?;
    Ok(rows.len())
}

#[tokio::test]
async fn an_order_failure_rolls_back_acceptance_and_the_whole_intent() -> Result<()> {
    let _gate = GATE.lock().await;
    prepay::wire(&FAKE);
    FAKE.reset(0);
    let world = ready().await?;
    let sent = sent_quote(&world).await?;
    xlarge_platform::utm::remember(
        &world.handle,
        "quote",
        &sent.row.id,
        xlarge_platform::utm::Capture {
            source: Some("newsletter".into()),
            medium: Some("email".into()),
            campaign: Some("spring".into()),
        },
    )
    .await?;
    world
        .handle
        .conn()
        .query(
            "DEFINE EVENT OVERWRITE test_refuses_accepted_order ON TABLE sales_order
             WHEN $event = 'CREATE' THEN { THROW '{\"code\":\"test.order_failed\"}' };",
        )
        .await?
        .check()?;

    let refused = actions::accept(&world.ctx, at(&sent))
        .await
        .expect_err("order creation fails");
    assert_eq!(refused.code, "test.order_failed");
    let quote = actions::get(&world.handle, &sent.row.id).await?;
    assert_eq!(quote.row.state, "sent");
    assert!(quote.orders.is_empty());
    assert!(!quote.payment_pending);
    assert_eq!(acceptance_events(&world).await?, 0);
    assert!(FAKE.requests().is_empty());

    world
        .handle
        .conn()
        .query("REMOVE EVENT test_refuses_accepted_order ON TABLE sales_order;")
        .await?
        .check()?;
    let accepted = actions::accept(&world.ctx, at(&sent)).await?;
    assert_eq!(accepted.row.state, "accepted");
    assert!(!accepted.payment_pending);
    let expected = world.handle.keyed_digest(
        "sales.acceptance",
        &format!("{}:{}", sent.row.id, sent.row.version + 1),
    );
    let intent = intent(&world).await?;
    assert_eq!(intent["id"], expected);
    assert_eq!(intent["key"], expected);
    assert_eq!(intent["accepted_version"], sent.row.version + 1);
    assert_eq!(intent["amount_minor"], 3_600);
    assert_eq!(intent["currency"], "TRY");
    assert_eq!(intent["state"], "requested");
    let kept = xlarge_platform::utm::of(
        &world.handle,
        "order",
        intent["order"].as_str().expect("order"),
    )
    .await?
    .expect("the campaign followed the prepaid order");
    assert_eq!(kept.source.as_deref(), Some("newsletter"));
    assert_eq!(kept.medium.as_deref(), Some("email"));
    assert_eq!(kept.campaign.as_deref(), Some("spring"));
    assert_eq!(FAKE.requests(), vec![expected]);
    assert_eq!(acceptance_events(&world).await?, 1);
    Ok(())
}

#[tokio::test]
async fn a_failure_before_the_payment_call_leaves_a_visible_retry() -> Result<()> {
    payment_failure_resumes(1, 0).await
}

#[tokio::test]
async fn a_failure_after_the_payment_call_retries_with_the_same_key() -> Result<()> {
    payment_failure_resumes(2, 1).await
}

async fn payment_failure_resumes(mode: u8, requests_after_failure: usize) -> Result<()> {
    let _gate = GATE.lock().await;
    prepay::wire(&FAKE);
    FAKE.reset(mode);
    let world = ready().await?;
    let sent = sent_quote(&world).await?;

    let accepted = actions::accept(&world.ctx, at(&sent)).await?;
    assert_eq!(accepted.row.state, "accepted");
    assert!(accepted.payment_pending);
    let orders = orders::of_quote(&world.handle, &sent.row.id).await?;
    assert_eq!(orders.len(), 1);
    let pending = intent(&world).await?;
    assert_eq!(pending["state"], "pending");
    assert_eq!(pending["amount_minor"], 3_600);
    assert_eq!(FAKE.requests().len(), requests_after_failure);
    assert_eq!(acceptance_events(&world).await?, 1);

    FAKE.mode.store(0, Ordering::SeqCst);
    let resumed = actions::accept(&world.ctx, at(&sent)).await?;
    assert!(!resumed.payment_pending);
    let finished = intent(&world).await?;
    assert_eq!(finished["id"], pending["id"]);
    assert_eq!(finished["key"], pending["key"]);
    assert_eq!(finished["order"], pending["order"]);
    assert_eq!(finished["state"], "requested");
    let same_orders = orders::of_quote(&world.handle, &sent.row.id).await?;
    assert_eq!(same_orders.len(), 1);
    assert_eq!(same_orders[0].id, orders[0].id);
    assert_eq!(
        FAKE.requests(),
        vec![pending["key"].as_str().expect("key").to_string()]
    );
    assert_eq!(acceptance_events(&world).await?, 1);
    Ok(())
}

#[tokio::test]
async fn concurrent_accepts_make_one_order_one_intent_and_one_payment_request() -> Result<()> {
    let _gate = GATE.lock().await;
    prepay::wire(&FAKE);
    FAKE.reset(0);
    let world = ready().await?;
    let sent = sent_quote(&world).await?;

    let (left, right) = tokio::join!(
        actions::accept(&world.ctx, at(&sent)),
        actions::accept(&world.ctx, at(&sent))
    );
    assert!(left.is_ok() || right.is_ok(), "one acceptance commits");
    for result in [left, right] {
        if let Err(err) = result {
            assert!(matches!(
                err.code.as_str(),
                "sales.stale" | "sales.quote_not_sent"
            ));
        }
    }
    let accepted = actions::get(&world.handle, &sent.row.id).await?;
    assert_eq!(accepted.row.state, "accepted");
    assert!(!accepted.payment_pending);
    assert_eq!(accepted.orders.len(), 1);
    let intent = intent(&world).await?;
    assert_eq!(intent["state"], "requested");
    assert_eq!(
        FAKE.requests(),
        vec![intent["key"].as_str().expect("key").to_string()]
    );
    assert_eq!(acceptance_events(&world).await?, 1);
    Ok(())
}
