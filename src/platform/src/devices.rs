//! The local device bridge through a port this product owns (spec 192, group H).
//!
//! The desktop app of spec 194 hosts a WebSocket on this machine. One JSON
//! message is one job: read the scale, print a label or a receipt, or take a
//! barcode scan. The door side pairs once per session and checks the page's
//! origin, as the signer of spec 159 does. The adapter is proved against a
//! fake; no device and no network are needed in a test.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, OnceLock};

use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;

use crate::error::{AppError, Result};

/// What a job asks of the box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "job", rename_all = "camelCase")]
pub enum Kind {
    Scale,
    Print {
        /// `label` or `receipt`.
        paper: String,
        body: String,
    },
    Scan,
}

/// One job, at one named device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub device: String,
    #[serde(flatten)]
    pub kind: Kind,
}

/// What the box answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "done", rename_all = "camelCase")]
pub enum Done {
    Weight {
        /// Whole grams, so a scale never answers a float.
        grams: i64,
    },
    Printed {
        reference: String,
    },
    Scanned {
        barcode: String,
    },
}

/// Run one job at the local box. Boxed so a host or a test holds one
/// implementation.
pub trait Bridge: Send + Sync {
    fn run<'a>(&'a self, job: &'a Job) -> Pin<Box<dyn Future<Output = Result<Done>> + Send + 'a>>;
}

static PORT: OnceLock<&'static dyn Bridge> = OnceLock::new();

/// The host or a test wires one answer. A second call is ignored.
pub fn wire(port: &'static dyn Bridge) {
    let _ = PORT.set(port);
}

/// The wired bridge, or the local WebSocket adapter.
pub fn bridge() -> Box<dyn Bridge> {
    match PORT.get().copied() {
        Some(port) => Box::new(Ref(port)),
        None => Box::new(LocalBridge::new()),
    }
}

struct Ref(&'static dyn Bridge);

impl Bridge for Ref {
    fn run<'a>(&'a self, job: &'a Job) -> Pin<Box<dyn Future<Output = Result<Done>> + Send + 'a>> {
        self.0.run(job)
    }
}

pub const URL: &str = "XLARGE_DEVICE_BRIDGE";
pub const TOKEN: &str = "XLARGE_DEVICE_TOKEN";
pub const ORIGIN: &str = "XLARGE_ORIGIN";
pub const DEFAULT_URL: &str = "ws://127.0.0.1:8731/devices";

/// The local WebSocket the desktop app hosts.
pub struct LocalBridge {
    url: String,
    token: Option<String>,
    origin: String,
}

impl LocalBridge {
    pub fn new() -> Self {
        Self::at(
            variable(URL, DEFAULT_URL),
            token(TOKEN),
            variable(ORIGIN, "https://xl.example"),
        )
    }

    pub fn at(url: impl Into<String>, token: Option<String>, origin: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            token,
            origin: origin.into(),
        }
    }
}

impl Default for LocalBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl Bridge for LocalBridge {
    fn run<'a>(&'a self, job: &'a Job) -> Pin<Box<dyn Future<Output = Result<Done>> + Send + 'a>> {
        Box::pin(async move {
            if job.device.trim().is_empty() {
                return Err(AppError::new("devices.unknown_device").on_field("device"));
            }
            let Some(token) = &self.token else {
                return Err(AppError::new("devices.no_token"));
            };
            let mut request = self
                .url
                .clone()
                .into_client_request()
                .map_err(|_| AppError::new("devices.bad_bridge"))?;
            request.headers_mut().insert(
                "origin",
                HeaderValue::from_str(&self.origin)
                    .map_err(|_| AppError::new("devices.bad_bridge"))?,
            );
            request.headers_mut().insert(
                "authorization",
                HeaderValue::from_str(&format!("Bearer {token}"))
                    .map_err(|_| AppError::new("devices.no_token"))?,
            );
            let (mut socket, _) = tokio_tungstenite::connect_async(request)
                .await
                .map_err(|_| AppError::new("devices.no_bridge"))?;
            let body =
                serde_json::to_string(job).map_err(|_| AppError::internal("devices.bad_job"))?;
            socket
                .send(Message::Text(body.into()))
                .await
                .map_err(|_| AppError::new("devices.no_bridge"))?;
            let answer = socket
                .next()
                .await
                .ok_or_else(|| AppError::new("devices.no_answer"))?
                .map_err(|_| AppError::new("devices.no_answer"))?;
            let text = answer
                .into_text()
                .map_err(|_| AppError::new("devices.bad_answer"))?;
            serde_json::from_str::<Done>(text.as_str())
                .map_err(|_| AppError::new("devices.bad_answer"))
        })
    }
}

/// How long a scale read may wait for the bridge.
///
/// `LocalBridge::run` waits on the socket with no deadline of its own. A
/// desktop app that accepts and never answers would hold the request. Ten
/// seconds is long enough for a scale on this machine and short enough that
/// the person is not left watching a spinner.
pub const BRIDGE_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Read the scale at `device`, giving the bridge `BRIDGE_WAIT`.
pub async fn scale(device: &str) -> Result<i64> {
    scale_within(device, BRIDGE_WAIT).await
}

/// The same read, with the caller's deadline. A wait that runs out is
/// `devices.no_answer`: the bridge did not answer.
pub async fn scale_within(device: &str, wait: std::time::Duration) -> Result<i64> {
    let job = Job {
        device: device.to_string(),
        kind: Kind::Scale,
    };
    let done = match tokio::time::timeout(wait, bridge().run(&job)).await {
        Ok(done) => done?,
        Err(_elapsed) => return Err(AppError::new("devices.no_answer")),
    };
    match done {
        Done::Weight { grams } => Ok(grams),
        _ => Err(AppError::new("devices.bad_answer")),
    }
}

/// Print a label or a receipt at `device`.
pub async fn print(device: &str, paper: &str, body: &str) -> Result<String> {
    match bridge()
        .run(&Job {
            device: device.to_string(),
            kind: Kind::Print {
                paper: paper.to_string(),
                body: body.to_string(),
            },
        })
        .await?
    {
        Done::Printed { reference } => Ok(reference),
        _ => Err(AppError::new("devices.bad_answer")),
    }
}

/// Take one barcode scan from `device`.
pub async fn scan(device: &str) -> Result<String> {
    match bridge()
        .run(&Job {
            device: device.to_string(),
            kind: Kind::Scan,
        })
        .await?
    {
        Done::Scanned { barcode } => Ok(barcode),
        _ => Err(AppError::new("devices.bad_answer")),
    }
}

/// The pairing code shown on the desktop app's window, and the token a page
/// holds after it has paired. Both last for this session only.
pub struct Session {
    inner: Mutex<Inner>,
}

struct Inner {
    code: Option<String>,
    token: Option<String>,
    wrong: u8,
}

const WRONG_LIMIT: u8 = 5;

fn fresh_code() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    format!("{:08x}", (now as u32) ^ (std::process::id() << 8))
}

fn same_secret(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let difference = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(difference) == 0
}

impl Session {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                code: Some(fresh_code()),
                token: None,
                wrong: 0,
            }),
        }
    }

    /// The code the window shows. Gone after a successful pair.
    pub fn code(&self) -> Option<String> {
        self.inner.lock().expect("the session lock").code.clone()
    }

    /// Spend the code once. A new code replaces it after five wrong tries.
    pub fn pair(&self, code: &str) -> Result<String> {
        let mut inner = self.inner.lock().expect("the session lock");
        match inner.code.as_deref() {
            Some(wanted) if same_secret(wanted, code) => {
                let token = format!("{}{}", fresh_code(), fresh_code());
                inner.code = None;
                inner.token = Some(token.clone());
                inner.wrong = 0;
                Ok(token)
            }
            Some(_) => {
                inner.wrong = inner.wrong.saturating_add(1);
                if inner.wrong >= WRONG_LIMIT {
                    inner.code = Some(fresh_code());
                    inner.wrong = 0;
                    Err(AppError::new("devices.code_replaced"))
                } else {
                    Err(AppError::new("devices.wrong_code"))
                }
            }
            None => Err(AppError::new("devices.already_paired")),
        }
    }

    /// Whether this bearer token is the one this session issued.
    pub fn token_matches(&self, token: &str) -> bool {
        let inner = self.inner.lock().expect("the session lock");
        match inner.token.as_deref() {
            Some(wanted) => same_secret(wanted, token),
            None => false,
        }
    }
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether `Origin` is a page the door was started for. No origin is no page.
pub fn origin_allowed(origin: Option<&str>, allowed: &[String]) -> bool {
    match origin {
        None => false,
        Some(origin) => {
            let origin = origin.trim_end_matches('/').to_ascii_lowercase();
            allowed
                .iter()
                .any(|wanted| wanted.trim_end_matches('/').to_ascii_lowercase() == origin)
        }
    }
}

/// Whether `Host` is this machine's loopback.
pub fn host_is_local(host: Option<&str>) -> bool {
    let Some(host) = host.map(str::trim) else {
        return false;
    };
    let name = if let Some(inner) = host.strip_prefix('[') {
        let end = inner.find(']').unwrap_or(0);
        &inner[..end]
    } else {
        host.rsplit_once(':')
            .map(|(name, port)| {
                if port.chars().all(|c| c.is_ascii_digit()) {
                    name
                } else {
                    host
                }
            })
            .unwrap_or(host)
    };
    matches!(name, "127.0.0.1" | "localhost" | "::1")
}

fn variable(name: &str, otherwise: &str) -> String {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| otherwise.to_string())
}

fn token(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fake {
        calls: AtomicUsize,
    }

    static FAKE: Fake = Fake {
        calls: AtomicUsize::new(0),
    };

    impl Bridge for Fake {
        fn run<'a>(
            &'a self,
            job: &'a Job,
        ) -> Pin<Box<dyn Future<Output = Result<Done>> + Send + 'a>> {
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                match &job.kind {
                    Kind::Scale => Ok(Done::Weight { grams: 12_345 }),
                    Kind::Print { paper, body } => {
                        assert_eq!(paper, "label");
                        assert_eq!(body, "A chair");
                        Ok(Done::Printed {
                            reference: "PR-1".into(),
                        })
                    }
                    Kind::Scan => Ok(Done::Scanned {
                        barcode: "8690000000017".into(),
                    }),
                }
            })
        }
    }

    static WIRED: OnceLock<()> = OnceLock::new();

    fn wired() {
        WIRED.get_or_init(|| wire(&FAKE));
    }

    #[tokio::test]
    async fn a_scale_a_print_and_a_scan_come_through_the_port() -> Result<()> {
        wired();
        assert_eq!(scale("scale-1").await?, 12_345);
        assert_eq!(print("printer-1", "label", "A chair").await?, "PR-1");
        assert_eq!(scan("reader-1").await?, "8690000000017");
        Ok(())
    }

    #[tokio::test]
    async fn an_unknown_device_is_refused_before_a_call() -> Result<()> {
        let port = LocalBridge::at(DEFAULT_URL, Some("t-1".into()), "https://xl.example");
        assert_eq!(
            port.run(&Job {
                device: " ".into(),
                kind: Kind::Scale,
            })
            .await
            .expect_err("no device")
            .code,
            "devices.unknown_device"
        );
        Ok(())
    }

    #[test]
    fn a_job_crosses_as_the_json_the_desktop_app_reads() {
        let job = Job {
            device: "scale-1".into(),
            kind: Kind::Scale,
        };
        let json = serde_json::to_string(&job).expect("json");
        assert_eq!(json, r#"{"device":"scale-1","job":"scale"}"#);
        let back: Job = serde_json::from_str(&json).expect("back");
        assert_eq!(back, job);
        let answer: Done =
            serde_json::from_str(r#"{"done":"weight","grams":12345}"#).expect("answer");
        assert_eq!(answer, Done::Weight { grams: 12_345 });
    }

    #[test]
    fn the_door_pairs_once_and_checks_the_origin() {
        assert!(origin_allowed(
            Some("https://xl.example"),
            &["https://xl.example/".into()]
        ));
        assert!(!origin_allowed(
            Some("https://evil.example"),
            &["https://xl.example".into()]
        ));
        assert!(!origin_allowed(None, &["https://xl.example".into()]));
        assert!(host_is_local(Some("127.0.0.1:8731")));
        assert!(!host_is_local(Some("example.com")));
        let session = Session::new();
        let code = session.code().expect("a code");
        let token = session.pair(&code).expect("pairs");
        assert!(session.token_matches(&token));
        assert_eq!(
            session.pair(&code).expect_err("spent").code,
            "devices.already_paired"
        );
        assert!(!session.token_matches("other"));
    }
}
