//! SMS through one port (spec 192): send one, send many, read a delivery
//! report. A workspace names a provider and types its key on the
//! communication module's settings screen; a missing key makes no call.
//!
//! The adapters are small clients of their own through [`crate::egress`]. No
//! community crate, no live call in a test: a test wires [`fake::Fake`] or a
//! stand-in egress and reads the exact bytes. Keys are never logged and a
//! `Debug` prints no value.

pub mod fake;

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};

use base64::Engine;
use serde_json::{Value, json};

use crate::context::Ctx;
use crate::egress::{self, Egress};
use crate::error::{AppError, Result};

/// One message to send. The number is E.164, as `phone::kept` stores it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub to: String,
    pub body: String,
}

/// What a provider answered when it took a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub id: String,
}

/// Where one message stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Delivered,
    Pending,
    Failed,
    Unknown,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Delivered => "delivered",
            State::Pending => "pending",
            State::Failed => "failed",
            State::Unknown => "unknown",
        }
    }

    /// What a provider's own word means. Unknown words stay unknown rather
    /// than becoming a made-up success.
    pub fn of(word: &str) -> Self {
        match word.trim().to_ascii_lowercase().as_str() {
            "delivered" | "delivrd" | "success" | "sent" => State::Delivered,
            "pending" | "queued" | "accepted" | "sending" => State::Pending,
            "failed" | "undelivered" | "rejected" | "error" | "expired" => State::Failed,
            _ => State::Unknown,
        }
    }
}

/// A delivery report for one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub id: String,
    pub state: State,
    /// The provider's own word, kept for the screen and never parsed twice.
    pub said: String,
}

/// What one provider does: send one, send many, read a report.
///
/// The future is boxed so the host can hold one implementation behind a
/// function pointer, the way every other port in this product does.
pub trait Sms: Send + Sync {
    fn send<'a>(
        &'a self,
        message: &'a Message,
    ) -> Pin<Box<dyn Future<Output = Result<Receipt>> + Send + 'a>>;
    fn send_many<'a>(
        &'a self,
        messages: &'a [Message],
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Receipt>>> + Send + 'a>>;
    fn report<'a>(
        &'a self,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Report>> + Send + 'a>>;
}

static WIRED: OnceLock<&'static dyn Sms> = OnceLock::new();

/// What the host wires so a rule can send when no test stand-in is set.
/// The first one wins. The communication module's gateway is that host.
type Route = Arc<
    dyn Fn(Ctx, Message) -> Pin<Box<dyn Future<Output = Result<Receipt>> + Send>> + Send + Sync,
>;

static ROUTE: OnceLock<Route> = OnceLock::new();

/// Say, once, how a message leaves when no stand-in is wired. A second call
/// is ignored.
pub fn route_with(
    route: impl Fn(Ctx, Message) -> Pin<Box<dyn Future<Output = Result<Receipt>> + Send>>
    + Send
    + Sync
    + 'static,
) {
    let _ = ROUTE.set(Arc::new(route));
}

/// Send one message. A test's stand-in wins. Otherwise the host's route.
/// Neither is `automation.sms_not_configured`, and nothing is sent.
pub async fn deliver(ctx: &Ctx, message: Message) -> Result<Receipt> {
    if let Some(port) = wired() {
        return port.send(&message).await;
    }
    let Some(route) = ROUTE.get() else {
        return Err(AppError::new("automation.sms_not_configured"));
    };
    route(ctx.clone(), message).await
}

/// A test's stand-in. The first one wins for this process; the server never
/// calls it. A module checks this before it builds an adapter, so a test
/// proves the request without a socket.
pub fn stand_in(port: &'static dyn Sms) -> bool {
    WIRED.set(port).is_ok()
}

/// The wired stand-in, if a test gave one.
pub fn wired() -> Option<&'static dyn Sms> {
    WIRED.get().copied()
}

fn basic(user: &str, secret: &str) -> String {
    let pair = format!("{user}:{secret}");
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(pair)
    )
}

fn utf8(body: &[u8]) -> Result<String> {
    String::from_utf8(body.to_vec()).map_err(|_| AppError::new("sms.bad_answer"))
}

fn json_body(body: &[u8]) -> Result<Value> {
    serde_json::from_str(&utf8(body)?).map_err(|_| AppError::new("sms.bad_answer"))
}

fn accepted(answer: &egress::Answer) -> Result<Value> {
    if !(200..300).contains(&answer.status) {
        return Err(AppError::new("sms.refused").with("status", answer.status.to_string()));
    }
    json_body(&answer.body)
}

fn text(value: &Value, at: &[&str]) -> Option<String> {
    let mut node = value;
    for key in at {
        node = node.get(*key)?;
    }
    node.as_str()
        .map(str::to_string)
        .or_else(|| node.as_i64().map(|n| n.to_string()))
}

/// Application/x-www-form-urlencoded, enough for a phone number and a body.
fn form(pairs: &[(&str, &str)]) -> Vec<u8> {
    let mut out = String::new();
    for (key, value) in pairs {
        if !out.is_empty() {
            out.push('&');
        }
        out.push_str(&encode(key));
        out.push('=');
        out.push_str(&encode(value));
    }
    out.into_bytes()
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

// ───────────────────────────── Netgsm ─────────────────────────────

/// Netgsm's REST v2 send. A username and password, and the header the
/// message is sent under.
#[derive(Clone)]
pub struct Netgsm {
    username: String,
    password: String,
    header: String,
    egress: Egress,
}

impl std::fmt::Debug for Netgsm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Netgsm")
    }
}

impl Netgsm {
    pub const SEND: &'static str = "https://api.netgsm.com.tr/sms/rest/v2/send";
    pub const REPORT: &'static str = "https://api.netgsm.com.tr/sms/rest/v2/report";

    pub fn new(
        username: impl Into<String>,
        password: impl Into<String>,
        header: impl Into<String>,
    ) -> Self {
        Self::at(egress::current(), username, password, header)
    }

    pub fn at(
        egress: Egress,
        username: impl Into<String>,
        password: impl Into<String>,
        header: impl Into<String>,
    ) -> Self {
        Self {
            username: username.into(),
            password: password.into(),
            header: header.into(),
            egress,
        }
    }

    fn check(&self) -> Result<()> {
        if self.username.trim().is_empty()
            || self.password.trim().is_empty()
            || self.header.trim().is_empty()
        {
            return Err(AppError::new("sms.keys_missing"));
        }
        Ok(())
    }
}

impl Sms for Netgsm {
    fn send<'a>(
        &'a self,
        message: &'a Message,
    ) -> Pin<Box<dyn Future<Output = Result<Receipt>> + Send + 'a>> {
        Box::pin(async move {
            self.check()?;
            let body = serde_json::to_vec(&json!({
                "msgheader": self.header,
                "messages": [{ "msg": message.body, "no": message.to.trim_start_matches('+') }],
            }))
            .map_err(|_| AppError::internal("action.bad_output"))?;
            let answer = self
                .egress
                .call(
                    "POST",
                    Self::SEND,
                    vec![
                        ("content-type".into(), "application/json".into()),
                        (
                            "authorization".into(),
                            basic(&self.username, &self.password),
                        ),
                    ],
                    body,
                )
                .await?;
            let value = accepted(&answer)?;
            let code = text(&value, &["code"]).unwrap_or_default();
            if code != "00" && code != "0" {
                return Err(AppError::new("sms.refused").with("code", code));
            }
            let id = text(&value, &["jobid"])
                .or_else(|| text(&value, &["id"]))
                .ok_or_else(|| AppError::new("sms.bad_answer"))?;
            Ok(Receipt { id })
        })
    }

    fn send_many<'a>(
        &'a self,
        messages: &'a [Message],
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Receipt>>> + Send + 'a>> {
        Box::pin(async move {
            let mut out = Vec::with_capacity(messages.len());
            for message in messages {
                out.push(self.send(message).await?);
            }
            Ok(out)
        })
    }

    fn report<'a>(
        &'a self,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Report>> + Send + 'a>> {
        Box::pin(async move {
            self.check()?;
            let answer = self
                .egress
                .call(
                    "POST",
                    Self::REPORT,
                    vec![
                        ("content-type".into(), "application/json".into()),
                        (
                            "authorization".into(),
                            basic(&self.username, &self.password),
                        ),
                    ],
                    serde_json::to_vec(&json!({ "jobid": id }))
                        .map_err(|_| AppError::internal("action.bad_output"))?,
                )
                .await?;
            let value = accepted(&answer)?;
            let said = text(&value, &["status"])
                .or_else(|| text(&value, &["state"]))
                .unwrap_or_default();
            Ok(Report {
                id: id.to_string(),
                state: State::of(&said),
                said,
            })
        })
    }
}

// ───────────────────────────── İleti Merkezi ─────────────────────────────

/// İleti Merkezi's JSON send. A key and its hash, and the sender's header.
#[derive(Clone)]
pub struct IletiMerkezi {
    key: String,
    hash: String,
    header: String,
    egress: Egress,
}

impl std::fmt::Debug for IletiMerkezi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IletiMerkezi")
    }
}

impl IletiMerkezi {
    pub const SEND: &'static str = "https://api.iletimerkezi.com/v1/send-sms/json";
    pub const REPORT: &'static str = "https://api.iletimerkezi.com/v1/get-report/json";

    pub fn new(key: impl Into<String>, hash: impl Into<String>, header: impl Into<String>) -> Self {
        Self::at(egress::current(), key, hash, header)
    }

    pub fn at(
        egress: Egress,
        key: impl Into<String>,
        hash: impl Into<String>,
        header: impl Into<String>,
    ) -> Self {
        Self {
            key: key.into(),
            hash: hash.into(),
            header: header.into(),
            egress,
        }
    }

    fn check(&self) -> Result<()> {
        if self.key.trim().is_empty()
            || self.hash.trim().is_empty()
            || self.header.trim().is_empty()
        {
            return Err(AppError::new("sms.keys_missing"));
        }
        Ok(())
    }

    fn auth(&self) -> Value {
        json!({ "key": self.key, "hash": self.hash })
    }
}

impl Sms for IletiMerkezi {
    fn send<'a>(
        &'a self,
        message: &'a Message,
    ) -> Pin<Box<dyn Future<Output = Result<Receipt>> + Send + 'a>> {
        Box::pin(async move {
            self.check()?;
            let body = serde_json::to_vec(&json!({
                "request": {
                    "authentication": self.auth(),
                    "header": { "sender": self.header },
                    "message": { "text": message.body, "receipts": [{ "number": message.to }] },
                }
            }))
            .map_err(|_| AppError::internal("action.bad_output"))?;
            let answer = self
                .egress
                .call(
                    "POST",
                    Self::SEND,
                    vec![("content-type".into(), "application/json".into())],
                    body,
                )
                .await?;
            let value = accepted(&answer)?;
            let code = text(&value, &["status", "code"]).unwrap_or_default();
            if code != "200" {
                return Err(AppError::new("sms.refused").with("code", code));
            }
            let id = text(&value, &["order", "id"])
                .or_else(|| text(&value, &["id"]))
                .ok_or_else(|| AppError::new("sms.bad_answer"))?;
            Ok(Receipt { id })
        })
    }

    fn send_many<'a>(
        &'a self,
        messages: &'a [Message],
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Receipt>>> + Send + 'a>> {
        Box::pin(async move {
            let mut out = Vec::with_capacity(messages.len());
            for message in messages {
                out.push(self.send(message).await?);
            }
            Ok(out)
        })
    }

    fn report<'a>(
        &'a self,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Report>> + Send + 'a>> {
        Box::pin(async move {
            self.check()?;
            let answer = self
                .egress
                .call(
                    "POST",
                    Self::REPORT,
                    vec![("content-type".into(), "application/json".into())],
                    serde_json::to_vec(&json!({
                        "request": { "authentication": self.auth(), "order": { "id": id } }
                    }))
                    .map_err(|_| AppError::internal("action.bad_output"))?,
                )
                .await?;
            let value = accepted(&answer)?;
            let said = text(&value, &["status", "message"])
                .or_else(|| text(&value, &["state"]))
                .unwrap_or_default();
            Ok(Report {
                id: id.to_string(),
                state: State::of(&said),
                said,
            })
        })
    }
}

// ───────────────────────────── Twilio ─────────────────────────────

/// Twilio's Messages API. An account SID, its auth token and the sender.
#[derive(Clone)]
pub struct Twilio {
    account: String,
    token: String,
    from: String,
    egress: Egress,
}

impl std::fmt::Debug for Twilio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Twilio")
    }
}

impl Twilio {
    pub const BASE: &'static str = "https://api.twilio.com/2010-04-01/Accounts";

    pub fn new(
        account: impl Into<String>,
        token: impl Into<String>,
        from: impl Into<String>,
    ) -> Self {
        Self::at(egress::current(), account, token, from)
    }

    pub fn at(
        egress: Egress,
        account: impl Into<String>,
        token: impl Into<String>,
        from: impl Into<String>,
    ) -> Self {
        Self {
            account: account.into(),
            token: token.into(),
            from: from.into(),
            egress,
        }
    }

    fn check(&self) -> Result<()> {
        if self.account.trim().is_empty()
            || self.token.trim().is_empty()
            || self.from.trim().is_empty()
        {
            return Err(AppError::new("sms.keys_missing"));
        }
        Ok(())
    }

    fn messages(&self) -> String {
        format!("{}/{}/Messages.json", Self::BASE, self.account)
    }

    fn one(&self, id: &str) -> String {
        format!("{}/{}/Messages/{id}.json", Self::BASE, self.account)
    }

    fn auth(&self) -> (String, String) {
        ("authorization".into(), basic(&self.account, &self.token))
    }
}

impl Sms for Twilio {
    fn send<'a>(
        &'a self,
        message: &'a Message,
    ) -> Pin<Box<dyn Future<Output = Result<Receipt>> + Send + 'a>> {
        Box::pin(async move {
            self.check()?;
            let body = form(&[
                ("To", message.to.as_str()),
                ("From", self.from.as_str()),
                ("Body", message.body.as_str()),
            ]);
            let answer = self
                .egress
                .call(
                    "POST",
                    &self.messages(),
                    vec![
                        (
                            "content-type".into(),
                            "application/x-www-form-urlencoded".into(),
                        ),
                        self.auth(),
                    ],
                    body,
                )
                .await?;
            let value = accepted(&answer)?;
            let id = text(&value, &["sid"]).ok_or_else(|| AppError::new("sms.bad_answer"))?;
            Ok(Receipt { id })
        })
    }

    fn send_many<'a>(
        &'a self,
        messages: &'a [Message],
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Receipt>>> + Send + 'a>> {
        Box::pin(async move {
            let mut out = Vec::with_capacity(messages.len());
            for message in messages {
                out.push(self.send(message).await?);
            }
            Ok(out)
        })
    }

    fn report<'a>(
        &'a self,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Report>> + Send + 'a>> {
        Box::pin(async move {
            self.check()?;
            let answer = self
                .egress
                .call("GET", &self.one(id), vec![self.auth()], Vec::new())
                .await?;
            let value = accepted(&answer)?;
            let said = text(&value, &["status"]).unwrap_or_default();
            Ok(Report {
                id: id.to_string(),
                state: State::of(&said),
                said,
            })
        })
    }
}

/// The provider a workspace named, as its settings store it.
pub fn provider(word: &str) -> Option<&'static str> {
    match word.trim().to_ascii_lowercase().as_str() {
        "netgsm" => Some("netgsm"),
        "iletimerkezi" | "ileti_merkezi" | "ileti-merkezi" => Some("iletimerkezi"),
        "twilio" => Some("twilio"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egress::{Answer, Deliver, Outgoing, Resolve};
    use std::net::Ipv4Addr;
    use std::sync::{Arc, Mutex};

    fn fake_server(answer: &'static str, seen: Arc<Mutex<Vec<Outgoing>>>) -> Egress {
        let resolve: Resolve =
            Arc::new(|_| Box::pin(async { Ok(vec![Ipv4Addr::new(93, 184, 216, 34).into()]) }));
        let send: Deliver = Arc::new(move |outgoing| {
            seen.lock().expect("seen").push(outgoing);
            Box::pin(async move {
                Ok(Answer {
                    status: 200,
                    body: answer.as_bytes().to_vec(),
                })
            })
        });
        Egress::stand_in(resolve, send)
    }

    fn one() -> Message {
        Message {
            to: "+905551112233".into(),
            body: "Your receipt is ready".into(),
        }
    }

    #[tokio::test]
    async fn netgsm_sends_the_header_and_reads_the_job() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let gateway = Netgsm::at(
            fake_server(r#"{"code":"00","jobid":"J-1"}"#, seen.clone()),
            "user",
            "pass",
            "ACME",
        );
        let receipt = gateway.send(&one()).await?;
        assert_eq!(receipt.id, "J-1");
        let calls = seen.lock().expect("seen");
        let call = &calls[0];
        assert_eq!(call.method, "POST");
        assert_eq!(call.host, "api.netgsm.com.tr");
        assert!(String::from_utf8_lossy(&call.body).contains("5551112233"));
        assert!(
            call.headers
                .iter()
                .any(|(name, value)| name == "authorization" && value.starts_with("Basic "))
        );
        Ok(())
    }

    #[tokio::test]
    async fn ileti_merkezi_reads_the_order() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let gateway = IletiMerkezi::at(
            fake_server(
                r#"{"status":{"code":200},"order":{"id":"O-1"}}"#,
                seen.clone(),
            ),
            "key",
            "hash",
            "ACME",
        );
        let receipt = gateway.send(&one()).await?;
        assert_eq!(receipt.id, "O-1");
        let calls = seen.lock().expect("seen");
        let body = String::from_utf8_lossy(&calls[0].body);
        assert!(body.contains("\"authentication\""));
        assert!(body.contains("+905551112233"));
        Ok(())
    }

    #[tokio::test]
    async fn twilio_posts_a_form_and_reads_the_sid() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let gateway = Twilio::at(
            fake_server(r#"{"sid":"SM-1","status":"queued"}"#, seen.clone()),
            "AC123",
            "token",
            "+15550000000",
        );
        let receipt = gateway.send(&one()).await?;
        assert_eq!(receipt.id, "SM-1");
        let calls = seen.lock().expect("seen");
        let body = String::from_utf8_lossy(&calls[0].body);
        assert!(body.contains("To=%2B905551112233"));
        assert!(calls[0].url.contains("/Accounts/AC123/Messages.json"));
        Ok(())
    }

    #[tokio::test]
    async fn a_missing_key_refuses_before_any_call() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let gateway = Netgsm::at(fake_server("{}", seen.clone()), "", "", "");
        let refused = gateway.send(&one()).await;
        assert_eq!(refused.expect_err("no key").code, "sms.keys_missing");
        assert!(seen.lock().expect("seen").is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_delivery_report_is_read_back() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let gateway = Twilio::at(
            fake_server(r#"{"sid":"SM-1","status":"delivered"}"#, seen.clone()),
            "AC123",
            "token",
            "+15550000000",
        );
        let report = gateway.report("SM-1").await?;
        assert_eq!(report.state, State::Delivered);
        assert_eq!(seen.lock().expect("seen")[0].method, "GET");
        Ok(())
    }
}
