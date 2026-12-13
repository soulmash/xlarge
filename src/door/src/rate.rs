//! An optional extra cap on how often one caller may ask (spec 023).
//!
//! A caller is a session or an API key, by its token; one with neither is the
//! address it came from — the trusted proxy's header when the connection is
//! the proxy's, never a header anybody could write (`http::caller`). Each may
//! make so many requests to the API a minute; the next is refused with
//! `rate.limited` and a `Retry-After`. It is off unless the operator sets
//! `XLARGE_RATE_PER_MINUTE`: the door's own guard (spec 169) is the limit that
//! separates ordinary from costly asks and counts a proved session on its own.
//! The limits that already exist — sign-in, codes, the demo — stay where they
//! are. What is the same for everybody and says nothing about a workspace — the
//! client's own files, its dictionaries, the API document, the health check —
//! is not counted: behind a proxy that writes no address, every visitor of the
//! sign-in page is one caller, and the words of a page must not be what runs
//! out.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tokio::sync::Mutex;
use xlarge_platform::error::AppError;

use crate::http::{ApiError, ClientHeader};

/// The cap this optional layer held by default before the door's own guard
/// (spec 169). An operator's setting replaces it; nothing falls back to it now.
pub const PER_MINUTE: u32 = 100;

/// Past this many callers counted at once, the ones from a minute gone by are
/// forgotten, so a flood of addresses cannot make the count itself the thing
/// that runs the server out of memory.
const MOST_CALLERS: usize = 50_000;

/// The API, and the XML-RPC door (spec 195). A page's words, the language
/// registry and the API document are not counted: behind a proxy that writes no address, every
/// visitor of the sign-in page is one caller.
fn counted(path: &str) -> bool {
    (path.starts_with("/api/") || path.starts_with("/xmlrpc/"))
        && !path.starts_with("/api/v1/i18n/")
        && path != "/api/v1/languages"
        && path != "/api/v1/openapi.json"
}

/// The counts, shared by every request one router answers.
#[derive(Clone)]
pub struct Rate {
    per_minute: u32,
    header: Option<ClientHeader>,
    counts: Arc<Mutex<HashMap<String, (i64, u32)>>>,
}

impl Rate {
    pub fn new(per_minute: u32, header: Option<ClientHeader>) -> Self {
        Self {
            per_minute,
            header,
            counts: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Who is asking, as this limit counts them. A token is kept only as its
    /// digest: a list of live tokens in memory is not something to hold.
    async fn caller_of(&self, headers: &HeaderMap, peer: Option<SocketAddr>) -> String {
        if let Some(token) = crate::http::bearer(headers) {
            return format!("token:{}", xlarge_platform::identity::digest_of(token));
        }
        format!(
            "address:{}",
            crate::http::caller(self.header.as_ref(), headers, peer).await
        )
    }

    /// Counted, and whether this one is over: the seconds to wait if it is.
    async fn over(&self, caller: String, now: i64) -> Option<i64> {
        let minute = now.div_euclid(60);
        let mut counts = self.counts.lock().await;
        if counts.len() >= MOST_CALLERS {
            counts.retain(|_, (at, _)| *at == minute);
        }
        let count = counts.entry(caller).or_insert((minute, 0));
        if count.0 != minute {
            *count = (minute, 0);
        }
        count.1 = count.1.saturating_add(1);
        (count.1 > self.per_minute).then(|| 60 - now.rem_euclid(60))
    }
}

/// The layer: every request to the API, and to the XML-RPC door, counted
/// against its caller.
pub async fn limit(State(rate): State<Rate>, request: Request, next: Next) -> Response {
    if !counted(request.uri().path()) {
        return next.run(request).await;
    }
    let peer = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(at)| *at);
    let caller = rate.caller_of(&request.headers().clone(), peer).await;
    match rate.over(caller, chrono::Utc::now().timestamp()).await {
        None => next.run(request).await,
        Some(wait) => {
            let mut response =
                ApiError::from(AppError::too_many("rate.limited").with("seconds", wait))
                    .into_response();
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(wait));
            response
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::TrustedProxy;
    use axum::http::HeaderName;

    /// Two visitors with no session behind the same proxy are two callers,
    /// each by the address the proxy wrote; the same header written by
    /// somebody who is not the proxy is that somebody (2026-10-03).
    #[tokio::test]
    async fn visitors_behind_the_proxy_are_counted_apart_by_their_own_address() {
        let rate = Rate::new(
            2,
            Some(ClientHeader {
                name: HeaderName::from_static("x-forwarded-for"),
                proxy: TrustedProxy::named("10.0.0.2"),
                port: None,
            }),
        );
        let proxy: SocketAddr = "10.0.0.2:5000".parse().expect("an address");
        let written = |address: &str| {
            let mut headers = HeaderMap::new();
            headers.insert("x-forwarded-for", address.parse().expect("a header"));
            headers
        };
        let one = rate.caller_of(&written("203.0.113.5"), Some(proxy)).await;
        let other = rate.caller_of(&written("203.0.113.6"), Some(proxy)).await;
        assert_ne!(one, other);
        let forged = rate
            .caller_of(
                &written("203.0.113.5"),
                Some("198.51.100.9:4000".parse().expect("an address")),
            )
            .await;
        assert_ne!(forged, one, "a header from outside counts for nothing");
        let at = 1_790_000_000 - 1_790_000_000 % 60;
        assert_eq!(rate.over(one.clone(), at).await, None);
        assert_eq!(rate.over(one.clone(), at).await, None);
        assert!(rate.over(one, at).await.is_some());
        assert_eq!(rate.over(other, at).await, None, "the other visitor");
    }

    #[tokio::test]
    async fn the_count_starts_again_each_minute_and_each_caller_has_their_own() {
        let rate = Rate::new(3, None);
        let at = 1_790_000_000 - 1_790_000_000 % 60;
        for _ in 0..3 {
            assert_eq!(rate.over("a".into(), at).await, None);
        }
        assert_eq!(rate.over("a".into(), at + 15).await, Some(45));
        assert_eq!(rate.over("b".into(), at + 15).await, None, "another caller");
        assert_eq!(
            rate.over("a".into(), at + 60).await,
            None,
            "the next minute"
        );
    }

    #[test]
    fn xmlrpc_is_counted_with_the_api() {
        assert!(counted("/xmlrpc/2/object"));
        assert!(counted("/api/v1/action"));
        assert!(!counted("/api/v1/i18n/tr"));
        assert!(!counted("/api/v1/languages"));
        assert!(!counted("/health"));
    }
}
