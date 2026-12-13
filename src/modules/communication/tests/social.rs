//! Social accounts (spec 192, group D): without a key nothing is called, and
//! the wired port is the one the module asks.

use std::future::Future;
use std::pin::Pin;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use xlarge_module_communication::social::{self, Account, Counts, Posted};
use xlarge_platform::error::{AppError, Result};

static CALLS: AtomicUsize = AtomicUsize::new(0);
static NO_KEY_CALLS: AtomicUsize = AtomicUsize::new(0);

struct Fake;

static FAKE: Fake = Fake;

impl social::Social for Fake {
    fn post<'a>(
        &'a self,
        account: &'a Account,
        text: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Posted>> + Send + 'a>> {
        Box::pin(async move {
            if account.token.is_none() {
                NO_KEY_CALLS.fetch_add(1, Ordering::SeqCst);
                return Err(AppError::new("communication.social_no_key"));
            }
            CALLS.fetch_add(1, Ordering::SeqCst);
            Ok(Posted {
                network: account.network.into(),
                id: "1".into(),
                url: format!("https://social.example/{text}"),
            })
        })
    }

    fn counts<'a>(
        &'a self,
        account: &'a Account,
    ) -> Pin<Box<dyn Future<Output = Result<Counts>> + Send + 'a>> {
        Box::pin(async move {
            if account.token.is_none() {
                NO_KEY_CALLS.fetch_add(1, Ordering::SeqCst);
                return Err(AppError::new("communication.social_no_key"));
            }
            CALLS.fetch_add(1, Ordering::SeqCst);
            Ok(Counts {
                network: account.network.into(),
                followers: 1,
                posts: 2,
                following: 3,
            })
        })
    }
}

static WIRED: LazyLock<()> = LazyLock::new(|| social::wire(&FAKE));

fn account(token: Option<&str>) -> Account {
    Account {
        network: "mastodon",
        base: "https://mastodon.example".into(),
        token: token.map(str::to_string),
    }
}

#[tokio::test]
async fn a_missing_key_makes_no_call_through_the_module() -> Result<()> {
    LazyLock::force(&WIRED);
    assert_eq!(
        social::social()
            .post(&account(None), "Hello")
            .await
            .expect_err("no key")
            .code,
        "communication.social_no_key"
    );
    Ok(())
}

#[tokio::test]
async fn a_keyed_account_posts_through_the_wired_port() -> Result<()> {
    LazyLock::force(&WIRED);
    let posted = social::social()
        .post(&account(Some("m-1")), "A chair")
        .await?;
    assert_eq!(posted.id, "1");
    assert!(posted.url.ends_with("A chair"), "{}", posted.url);
    let counts = social::social().counts(&account(Some("m-1"))).await?;
    assert_eq!(counts.followers, 1);
    Ok(())
}
