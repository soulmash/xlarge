//! The company's social accounts through a port this module owns (spec 192,
//! group D).
//!
//! One trait: post a message, and read the account's basic counts. Two
//! adapters — Mastodon, which needs no paid account, and X — each reached over
//! the server's own egress and proved against a fake in the tests.
//!
//! A network with no key is shown on the settings screen and is never called.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use xlarge_platform::egress::{self, Egress};
use xlarge_platform::error::{AppError, Result};

/// The networks this round ships an adapter for.
pub const NETWORKS: [&str; 2] = ["mastodon", "x"];

/// One workspace's account on one network. The token is read from the
/// environment and never shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub network: &'static str,
    pub base: String,
    pub token: Option<String>,
}

/// What a post answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Posted {
    pub network: String,
    pub id: String,
    pub url: String,
}

/// The basic counts a person reads beside the account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub network: String,
    pub followers: i64,
    pub posts: i64,
    pub following: i64,
}

/// Post one message, and read one account's counts. Boxed so a host or a test
/// can hold one implementation behind a pointer.
pub trait Social: Send + Sync {
    fn post<'a>(
        &'a self,
        account: &'a Account,
        text: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Posted>> + Send + 'a>>;

    fn counts<'a>(
        &'a self,
        account: &'a Account,
    ) -> Pin<Box<dyn Future<Output = Result<Counts>> + Send + 'a>>;
}

static PORT: OnceLock<&'static dyn Social> = OnceLock::new();

/// The host or a test wires one answer. A second call is ignored.
pub fn wire(port: &'static dyn Social) {
    let _ = PORT.set(port);
}

/// The wired port, or the adapters this build carries.
pub fn social() -> Box<dyn Social> {
    match PORT.get().copied() {
        Some(port) => Box::new(Ref(port)),
        None => Box::new(Networks::new()),
    }
}

struct Ref(&'static dyn Social);

impl Social for Ref {
    fn post<'a>(
        &'a self,
        account: &'a Account,
        text: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Posted>> + Send + 'a>> {
        self.0.post(account, text)
    }

    fn counts<'a>(
        &'a self,
        account: &'a Account,
    ) -> Pin<Box<dyn Future<Output = Result<Counts>> + Send + 'a>> {
        self.0.counts(account)
    }
}

/// Where each network's account is set.
pub const MASTODON_BASE: &str = "XLARGE_MASTODON";
pub const MASTODON_TOKEN: &str = "XLARGE_MASTODON_TOKEN";
pub const X_BASE: &str = "XLARGE_X";
pub const X_TOKEN: &str = "XLARGE_X_TOKEN";
pub const DEFAULT_MASTODON: &str = "https://mastodon.social";
pub const DEFAULT_X: &str = "https://api.x.com";

/// The accounts this server can reach, as the settings screen reads them.
pub fn accounts() -> Vec<Account> {
    vec![
        Account {
            network: "mastodon",
            base: variable(MASTODON_BASE, DEFAULT_MASTODON),
            token: token(MASTODON_TOKEN),
        },
        Account {
            network: "x",
            base: variable(X_BASE, DEFAULT_X),
            token: token(X_TOKEN),
        },
    ]
}

fn variable(name: &str, otherwise: &str) -> String {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| otherwise.to_string())
}

fn token(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// The two adapters, chosen by the account's network.
pub struct Networks {
    egress: Egress,
}

impl Networks {
    pub fn new() -> Self {
        Self {
            egress: egress::current(),
        }
    }

    pub fn at(egress: Egress) -> Self {
        Self { egress }
    }

    async fn call(
        &self,
        method: &'static str,
        url: &str,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> Result<xlarge_platform::egress::Answer> {
        self.egress.call(method, url, headers, body).await
    }
}

impl Default for Networks {
    fn default() -> Self {
        Self::new()
    }
}

impl Social for Networks {
    fn post<'a>(
        &'a self,
        account: &'a Account,
        text: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Posted>> + Send + 'a>> {
        Box::pin(async move {
            let Some(token) = &account.token else {
                return Err(
                    AppError::new("communication.social_no_key").with("network", account.network)
                );
            };
            let text = text.trim();
            if text.is_empty() {
                return Err(AppError::new("communication.social_needs_a_text").on_field("text"));
            }
            match account.network {
                "mastodon" => {
                    if text.chars().count() > 500 {
                        return Err(AppError::new("communication.social_too_long")
                            .with("network", "mastodon")
                            .with("limit", "500")
                            .on_field("text"));
                    }
                    let answer = self
                        .call(
                            "POST",
                            &format!("{}/api/v1/statuses", account.base),
                            vec![
                                ("accept".into(), "application/json".into()),
                                ("authorization".into(), format!("Bearer {token}")),
                                (
                                    "content-type".into(),
                                    "application/x-www-form-urlencoded".into(),
                                ),
                                ("user-agent".into(), "xlarge-erp".into()),
                            ],
                            format!("status={}", encode(text)).into_bytes(),
                        )
                        .await?;
                    if !(200..300).contains(&answer.status) {
                        return Err(AppError::new("communication.social_refused")
                            .with("network", "mastodon")
                            .with("status", answer.status.to_string()));
                    }
                    let posted: MastodonPost = serde_json::from_slice(&answer.body)
                        .map_err(|_| AppError::new("communication.social_bad_answer"))?;
                    Ok(Posted {
                        network: "mastodon".into(),
                        id: posted.id,
                        url: posted.url.unwrap_or_default(),
                    })
                }
                "x" => {
                    if text.chars().count() > 280 {
                        return Err(AppError::new("communication.social_too_long")
                            .with("network", "x")
                            .with("limit", "280")
                            .on_field("text"));
                    }
                    let body = serde_json::json!({ "text": text }).to_string();
                    let answer = self
                        .call(
                            "POST",
                            &format!("{}/2/tweets", account.base),
                            vec![
                                ("accept".into(), "application/json".into()),
                                ("authorization".into(), format!("Bearer {token}")),
                                ("content-type".into(), "application/json".into()),
                                ("user-agent".into(), "xlarge-erp".into()),
                            ],
                            body.into_bytes(),
                        )
                        .await?;
                    if !(200..300).contains(&answer.status) {
                        return Err(AppError::new("communication.social_refused")
                            .with("network", "x")
                            .with("status", answer.status.to_string()));
                    }
                    let posted: XPost = serde_json::from_slice(&answer.body)
                        .map_err(|_| AppError::new("communication.social_bad_answer"))?;
                    Ok(Posted {
                        network: "x".into(),
                        url: format!("https://x.com/i/status/{}", posted.data.id),
                        id: posted.data.id,
                    })
                }
                other => Err(AppError::new("communication.social_unknown").with("network", other)),
            }
        })
    }

    fn counts<'a>(
        &'a self,
        account: &'a Account,
    ) -> Pin<Box<dyn Future<Output = Result<Counts>> + Send + 'a>> {
        Box::pin(async move {
            let Some(token) = &account.token else {
                return Err(
                    AppError::new("communication.social_no_key").with("network", account.network)
                );
            };
            match account.network {
                "mastodon" => {
                    let answer = self
                        .call(
                            "GET",
                            &format!("{}/api/v1/accounts/verify_credentials", account.base),
                            vec![
                                ("accept".into(), "application/json".into()),
                                ("authorization".into(), format!("Bearer {token}")),
                                ("user-agent".into(), "xlarge-erp".into()),
                            ],
                            Vec::new(),
                        )
                        .await?;
                    if !(200..300).contains(&answer.status) {
                        return Err(AppError::new("communication.social_refused")
                            .with("network", "mastodon")
                            .with("status", answer.status.to_string()));
                    }
                    let counts: MastodonCounts = serde_json::from_slice(&answer.body)
                        .map_err(|_| AppError::new("communication.social_bad_answer"))?;
                    Ok(Counts {
                        network: "mastodon".into(),
                        followers: counts.followers_count,
                        posts: counts.statuses_count,
                        following: counts.following_count,
                    })
                }
                "x" => {
                    let answer = self
                        .call(
                            "GET",
                            &format!("{}/2/users/me?user.fields=public_metrics", account.base),
                            vec![
                                ("accept".into(), "application/json".into()),
                                ("authorization".into(), format!("Bearer {token}")),
                                ("user-agent".into(), "xlarge-erp".into()),
                            ],
                            Vec::new(),
                        )
                        .await?;
                    if !(200..300).contains(&answer.status) {
                        return Err(AppError::new("communication.social_refused")
                            .with("network", "x")
                            .with("status", answer.status.to_string()));
                    }
                    let counts: XCounts = serde_json::from_slice(&answer.body)
                        .map_err(|_| AppError::new("communication.social_bad_answer"))?;
                    Ok(Counts {
                        network: "x".into(),
                        followers: counts.data.public_metrics.followers_count,
                        posts: counts.data.public_metrics.tweet_count,
                        following: counts.data.public_metrics.following_count,
                    })
                }
                other => Err(AppError::new("communication.social_unknown").with("network", other)),
            }
        })
    }
}

#[derive(Deserialize)]
struct MastodonPost {
    id: String,
    #[serde(default)]
    url: Option<String>,
}

#[derive(Deserialize)]
struct MastodonCounts {
    #[serde(default)]
    followers_count: i64,
    #[serde(default)]
    statuses_count: i64,
    #[serde(default)]
    following_count: i64,
}

#[derive(Deserialize)]
struct XPost {
    data: XData,
}

#[derive(Deserialize)]
struct XData {
    id: String,
}

#[derive(Deserialize)]
struct XCounts {
    data: XMetrics,
}

#[derive(Deserialize)]
struct XMetrics {
    #[serde(default)]
    public_metrics: Metrics,
}

#[derive(Deserialize, Default)]
struct Metrics {
    #[serde(default)]
    followers_count: i64,
    #[serde(default)]
    tweet_count: i64,
    #[serde(default)]
    following_count: i64,
}

/// One account as a screen reads it. Never the token.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub network: String,
    pub key_set: bool,
    pub missing_key: bool,
    pub followers: Option<i64>,
    pub posts: Option<i64>,
    pub following: Option<i64>,
}

/// What the settings screen is shown: each network, whether a key opens, and
/// the counts it answered.
pub async fn settings() -> Vec<Shown> {
    let port = social();
    let mut shown = Vec::new();
    for account in accounts() {
        let key_set = account.token.is_some();
        // A missing key makes no call; the screen says so.
        let counts = if key_set {
            port.counts(&account).await.ok()
        } else {
            None
        };
        shown.push(Shown {
            network: account.network.to_string(),
            key_set,
            missing_key: !key_set,
            followers: counts.as_ref().map(|counts| counts.followers),
            posts: counts.as_ref().map(|counts| counts.posts),
            following: counts.as_ref().map(|counts| counts.following),
        });
    }
    shown
}

/// What a person posts: a message and the network it goes to.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Posting {
    pub network: String,
    pub text: String,
}

/// Post one message to one of the workspace's accounts.
pub async fn post(input: Posting) -> Result<Posted> {
    xlarge_platform::gate::reached(xlarge_platform::gate::Gate::Outgoing)?;
    let account = accounts()
        .into_iter()
        .find(|account| account.network == input.network)
        .ok_or_else(|| {
            AppError::new("communication.social_unknown")
                .with("network", input.network.clone())
                .on_field("network")
        })?;
    social().post(&account, &input.text).await
}

fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use std::sync::{Arc, Mutex};
    use xlarge_platform::egress::{Answer, Deliver, Outgoing, Resolve};

    fn at(status: u16, body: &str, seen: Arc<Mutex<Vec<Outgoing>>>) -> Networks {
        let resolve: Resolve =
            Arc::new(|_| Box::pin(async { Ok(vec![Ipv4Addr::new(93, 184, 216, 34).into()]) }));
        let body = body.as_bytes().to_vec();
        let send: Deliver = Arc::new(move |outgoing| {
            seen.lock().expect("seen").push(outgoing.clone());
            let body = body.clone();
            Box::pin(async move { Ok(Answer { status, body }) })
        });
        Networks::at(Egress::stand_in(resolve, send))
    }

    fn account(network: &'static str, token: Option<&str>) -> Account {
        Account {
            network,
            base: match network {
                "mastodon" => DEFAULT_MASTODON.into(),
                _ => DEFAULT_X.into(),
            },
            token: token.map(str::to_string),
        }
    }

    #[tokio::test]
    async fn mastodon_posts_and_reads_its_counts() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let posted = at(
            200,
            r#"{"id":"77","url":"https://mastodon.example/@acme/77"}"#,
            seen.clone(),
        );
        let answer = posted
            .post(&account("mastodon", Some("m-1")), "A new chair")
            .await?;
        assert_eq!(answer.id, "77");
        assert_eq!(answer.url, "https://mastodon.example/@acme/77");
        {
            let calls = seen.lock().expect("seen");
            assert_eq!(calls[0].method, "POST");
            assert!(
                calls[0].url.ends_with("/api/v1/statuses"),
                "{}",
                calls[0].url
            );
            assert_eq!(
                String::from_utf8_lossy(&calls[0].body),
                "status=A+new+chair"
            );
            assert!(
                calls[0]
                    .headers
                    .iter()
                    .any(|(name, value)| name == "authorization" && value == "Bearer m-1")
            );
        }

        let seen = Arc::new(Mutex::new(Vec::new()));
        let counts = at(
            200,
            r#"{"followers_count":12,"statuses_count":34,"following_count":5}"#,
            seen.clone(),
        );
        let found = counts.counts(&account("mastodon", Some("m-1"))).await?;
        assert_eq!(
            found,
            Counts {
                network: "mastodon".into(),
                followers: 12,
                posts: 34,
                following: 5
            }
        );
        assert!(
            seen.lock().expect("seen")[0]
                .url
                .ends_with("/api/v1/accounts/verify_credentials")
        );
        Ok(())
    }

    #[tokio::test]
    async fn x_posts_a_json_text_and_reads_public_metrics() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let posted = at(201, r#"{"data":{"id":"900"}}"#, seen.clone());
        let answer = posted
            .post(&account("x", Some("x-1")), "A new chair")
            .await?;
        assert_eq!(answer.id, "900");
        assert_eq!(answer.url, "https://x.com/i/status/900");
        {
            let calls = seen.lock().expect("seen");
            assert!(calls[0].url.ends_with("/2/tweets"));
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(&calls[0].body).expect("json"),
                serde_json::json!({"text": "A new chair"})
            );
        }

        let seen = Arc::new(Mutex::new(Vec::new()));
        let counts = at(
            200,
            r#"{"data":{"public_metrics":{"followers_count":9,"tweet_count":8,"following_count":7}}}"#,
            seen.clone(),
        );
        let found = counts.counts(&account("x", Some("x-1"))).await?;
        assert_eq!(found.followers, 9);
        assert_eq!(found.posts, 8);
        assert_eq!(found.following, 7);
        Ok(())
    }

    #[tokio::test]
    async fn a_missing_key_makes_no_call() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let port = at(200, "{}", seen.clone());
        assert_eq!(
            port.post(&account("mastodon", None), "Hello")
                .await
                .expect_err("no key")
                .code,
            "communication.social_no_key"
        );
        assert_eq!(
            port.counts(&account("x", None))
                .await
                .expect_err("no key")
                .code,
            "communication.social_no_key"
        );
        assert!(seen.lock().expect("seen").is_empty(), "no call was made");
        Ok(())
    }

    #[tokio::test]
    async fn a_long_message_is_refused_before_the_call() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let port = at(200, "{}", seen.clone());
        let long = "a".repeat(281);
        assert_eq!(
            port.post(&account("x", Some("x-1")), &long)
                .await
                .expect_err("too long")
                .code,
            "communication.social_too_long"
        );
        assert!(seen.lock().expect("seen").is_empty(), "no call was made");
        Ok(())
    }
}
