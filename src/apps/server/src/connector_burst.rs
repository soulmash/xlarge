//! How often one connector may call `/mcp` (spec 211 §7): a short burst, held
//! before anything is read from a database.
//!
//! The per-lending hourly rate (`xlarge_platform::lending::spend`) is what a
//! person lent; it is counted in the workspace's own database, so it is only
//! reached after the bearer was looked up there. This is the other limit: a
//! token bucket per presented bearer, in memory, asked before the workspace
//! record, the bearer, or anything else is read. A connector that calls more
//! than its burst allows is answered 429 with a `Retry-After` in whole
//! seconds, at least one.
//!
//! Before the lookup nothing says which connector a bearer is, so the bucket
//! is keyed by the bearer's digest, which is one-to-one with a connector's
//! access token. The token itself is not kept and never written to a log.
//!
//! The buckets are bounded: a caller rotating garbage bearers makes a new one
//! each time, so past `MOST_TOKENS` the ones that have refilled are forgotten
//! (a full bucket is the same as a new one), and then the oldest.
//!
//! Time comes from a `Clock` the router is given, so a walk moves it by hand
//! and never sleeps.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use xlarge_platform::error::AppError;

/// Calls a second one connector's access token may make to `/mcp`, and the
/// burst it may make at once (spec 211 §7: "a per-connector burst limit, e.g.
/// 10/s, 429 with `Retry-After`"). A bucket holds one second's worth.
pub const PER_SECOND: u32 = 10;

/// A test build's default: the walks that are not about this limit call
/// faster than a connector may (one tool after another, as fast as the
/// machine answers). The walks of this limit build their own `Burst` at
/// `PER_SECOND` on a clock they move by hand.
#[cfg(test)]
const TESTING_PER_SECOND: u32 = 100_000;

/// Above this many bearers counted at once, the refilled ones are forgotten,
/// then the oldest: about a megabyte and a half at the most.
pub const MOST_TOKENS: usize = 10_000;

/// The JSON-RPC code of the refusal, beside `-32001` (sign in first) and the
/// other `-320xx` codes `/mcp` answers with.
pub const TOO_MANY_CALLS: i64 = -32029;

/// One bucket's call, in the thousandths `Bucket::left` counts: a count is
/// not money, but this repository keeps no quantity in a float.
const CALL: u128 = 1_000;

/// Where the limit's time comes from: the machine's monotonic clock, or a
/// walk's hand.
#[derive(Clone)]
pub struct Clock(Arc<dyn Fn() -> Instant + Send + Sync>);

impl Clock {
    /// The machine's clock. What a running server uses.
    pub fn system() -> Self {
        Self(Arc::new(Instant::now))
    }

    /// Any source of instants: a walk's, moved by hand.
    #[cfg(test)]
    pub fn of(now: impl Fn() -> Instant + Send + Sync + 'static) -> Self {
        Self(Arc::new(now))
    }

    fn now(&self) -> Instant {
        (self.0)()
    }
}

/// What one bearer has left, in thousandths of a call, and when it was last
/// counted.
struct Bucket {
    left: u128,
    at: Instant,
}

impl Bucket {
    /// Take one call, or say how many whole seconds until there is one.
    fn take(&mut self, per_second: u32, now: Instant) -> Option<u64> {
        let rate = u128::from(per_second) * CALL;
        let elapsed = now.saturating_duration_since(self.at).as_nanos();
        self.left = (self.left + elapsed * rate / 1_000_000_000).min(rate);
        self.at = now;
        if self.left >= CALL {
            self.left -= CALL;
            return None;
        }
        // The missing thousandths over the thousandths a second brings, rounded
        // up: a `Retry-After` is whole seconds, and zero would say "now".
        let seconds = (CALL - self.left).div_ceil(rate);
        Some(u64::try_from(seconds).unwrap_or(u64::MAX).max(1))
    }

    /// Idle a whole second, a bucket is full again: forgetting it changes
    /// nothing.
    fn refilled(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.at) >= Duration::from_secs(1)
    }
}

/// The buckets, shared by every request one router answers.
#[derive(Clone)]
pub struct Burst {
    per_second: u32,
    most: usize,
    clock: Clock,
    buckets: Arc<Mutex<HashMap<String, Bucket>>>,
}

impl Burst {
    pub fn new(per_second: u32, most: usize, clock: Clock) -> Self {
        Self {
            per_second: per_second.max(1),
            most: most.max(1),
            clock,
            buckets: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// What a running server holds: `PER_SECOND`, `MOST_TOKENS`, the
    /// machine's clock. A test build's routers hold `TESTING_PER_SECOND`
    /// instead, as the door's guard holds `Limits::testing`.
    pub fn system() -> Self {
        #[cfg(test)]
        let per_second = TESTING_PER_SECOND;
        #[cfg(not(test))]
        let per_second = PER_SECOND;
        Self::new(per_second, MOST_TOKENS, Clock::system())
    }

    /// Count one call of this bearer, by its digest. `Some(seconds)` is the
    /// refusal.
    fn over(&self, digest: String) -> Option<u64> {
        let now = self.clock.now();
        let mut buckets = self
            .buckets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !buckets.contains_key(&digest) && buckets.len() >= self.most {
            buckets.retain(|_, bucket| !bucket.refilled(now));
            if buckets.len() >= self.most
                && let Some(oldest) = buckets
                    .iter()
                    .min_by_key(|(_, bucket)| bucket.at)
                    .map(|(digest, _)| digest.clone())
            {
                buckets.remove(&oldest);
            }
        }
        let rate = u128::from(self.per_second) * CALL;
        buckets
            .entry(digest)
            .or_insert(Bucket {
                left: rate,
                at: now,
            })
            .take(self.per_second, now)
    }

    /// How many bearers are counted now: what the walk of the bound reads.
    #[cfg(test)]
    pub fn held(&self) -> usize {
        self.buckets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }
}

/// What the layer is given: the buckets, and which workspaces this server
/// answers for, to name the tenant in the one log line.
#[derive(Clone)]
pub struct Limited {
    pub served: xlarge_door::workspaces::Served,
    pub burst: Burst,
}

/// The layer around the connector's routes, outside the one that takes the
/// workspace's turn (which reads the workspace's record on a server for many):
/// a POST to `/mcp` with a bearer is counted against that bearer, and one over
/// its burst is refused here.
pub async fn limit(State(limited): State<Limited>, request: Request, next: Next) -> Response {
    if request.uri().path() != "/mcp" || request.method() != Method::POST {
        return next.run(request).await;
    }
    // No bearer is the sign-in answer's to give, after this.
    let Some(digest) =
        xlarge_door::http::bearer(request.headers()).map(xlarge_platform::identity::digest_of)
    else {
        return next.run(request).await;
    };
    let Some(wait) = limited.burst.over(digest) else {
        return next.run(request).await;
    };
    // The host names the tenant without a read; no token, no digest of one.
    let tenant = limited
        .served
        .workspace_of(request.headers())
        .map(|tenant| tenant.as_str().to_string())
        .unwrap_or_default();
    tracing::warn!(
        tenant,
        wait,
        "a connector was refused for calling /mcp too often"
    );
    too_many_calls(wait)
}

/// The refusal: 429, `Retry-After`, and a JSON-RPC error as every other
/// refusal of `/mcp` is, carrying the door's own `too_many` body in its data.
fn too_many_calls(wait: u64) -> Response {
    let refused = AppError::too_many("connector.too_many_calls").with("seconds", wait);
    let mut response = (
        StatusCode::TOO_MANY_REQUESTS,
        Json(json!({
            "jsonrpc": "2.0",
            "id": null,
            "error": { "code": TOO_MANY_CALLS, "message": "too many calls", "data": refused }
        })),
    )
        .into_response();
    response
        .headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from(wait));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `Retry-After` is whole seconds and never zero, at any rate.
    #[test]
    fn the_wait_is_whole_seconds_and_at_least_one() {
        let start = Instant::now();
        let mut slow = Bucket {
            left: CALL,
            at: start,
        };
        assert_eq!(slow.take(1, start), None);
        assert_eq!(slow.take(1, start), Some(1));
        assert_eq!(slow.take(1, start + Duration::from_millis(999)), Some(1));
        assert_eq!(slow.take(1, start + Duration::from_secs(1)), None);
        let mut fast = Bucket { left: 0, at: start };
        assert_eq!(
            fast.take(PER_SECOND, start),
            Some(1),
            "a tenth, said as one"
        );
    }
}
