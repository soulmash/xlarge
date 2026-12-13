//! The credit wallet (spec 192, the `iap` row): an empty wallet refuses a
//! call, a top-up is a ledger row, and every spend leaves what remains.

use xlarge_module_partners::credits::{self, SM_SMS};
use xlarge_platform::error::Result;

#[tokio::test]
async fn an_empty_wallet_refuses_before_a_call_and_a_top_up_fills_it() -> Result<()> {
    let handle = crate::rules::ready().await?;
    assert_eq!(credits::wallet(&handle).await?.left, 0);
    assert_eq!(
        credits::charge(&handle, "sms", Some("first"))
            .await
            .expect_err("empty")
            .code,
        "partners.credits_empty"
    );
    assert_eq!(credits::wallet(&handle).await?.left, 0, "nothing moved");

    credits::top_up(&handle, 100, Some("purchase:one".into()), None).await?;
    credits::charge(&handle, "sms", Some("first")).await?;
    let wallet = credits::wallet(&handle).await?;
    assert_eq!(wallet.left, 100 - SM_SMS);
    let entries = credits::entries(&handle).await?;
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].kind, "sms");
    assert_eq!(entries[0].credits, -SM_SMS);
    assert_eq!(entries[1].kind, "purchase");
    assert_eq!(entries[1].credits, 100);
    Ok(())
}

#[tokio::test]
async fn a_purchase_pays_once_and_a_second_settle_adds_nothing() -> Result<()> {
    let handle = crate::rules::ready().await?;
    let purchase = credits::open_purchase(&handle, 500, 45_000, "try").await?;
    assert_eq!(purchase.state, "pending");
    let paid = credits::settle_purchase(&handle, &purchase.id).await?;
    assert_eq!(paid.state, "paid");
    assert_eq!(credits::wallet(&handle).await?.left, 500);
    credits::settle_purchase(&handle, &purchase.id).await?;
    assert_eq!(credits::wallet(&handle).await?.left, 500);
    Ok(())
}

/// Two finishes overlap on one purchase. The guarded write pays it once.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn two_settles_at_once_pay_the_purchase_once() -> Result<()> {
    let handle = crate::rules::ready().await?;
    let purchase = credits::open_purchase(&handle, 500, 45_000, "try").await?;
    let mut work = Vec::new();
    for _ in 0..16 {
        let handle = handle.clone();
        let id = purchase.id.clone();
        work.push(tokio::spawn(async move {
            credits::settle_purchase(&handle, &id).await
        }));
    }
    for task in work {
        task.await.expect("the task ran")?;
    }
    assert_eq!(credits::wallet(&handle).await?.left, 500);
    let purchases = credits::entries(&handle)
        .await?
        .into_iter()
        .filter(|entry| entry.kind == "purchase")
        .count();
    assert_eq!(purchases, 1);
    Ok(())
}

#[tokio::test]
async fn a_spend_below_nought_is_refused_and_the_balance_stays() -> Result<()> {
    let handle = crate::rules::ready().await?;
    credits::top_up(&handle, 3, None, None).await?;
    assert_eq!(
        credits::spend(&handle, "mining", 10, None)
            .await
            .expect_err("too little")
            .code,
        "partners.credits_empty"
    );
    assert_eq!(credits::wallet(&handle).await?.left, 3);
    Ok(())
}
