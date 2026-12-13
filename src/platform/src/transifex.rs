//! A translation platform with a Transifex-shaped adapter (spec 195).
//!
//! The host wires one implementation. A missing token answers
//! `transifex.keys_missing` and calls nothing. A test passes an
//! [`Egress`](crate::egress::Egress) stand-in; nothing here opens a socket.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use serde_json::Value;

use crate::egress::{Answer, Egress};
use crate::error::{AppError, Result};

/// What the translation platform does for one language: pull a PO file, and
/// push one back. The future is boxed so the host can keep one implementation.
pub trait Platform: Send + Sync {
    fn pull<'a>(
        &'a self,
        language: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<String>> + Send + 'a>>;
    fn push<'a>(
        &'a self,
        language: &'a str,
        po: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;
}

static WIRED: OnceLock<&'static dyn Platform> = OnceLock::new();

/// A test's stand-in. The first one wins for this process.
pub fn stand_in(port: &'static dyn Platform) -> bool {
    WIRED.set(port).is_ok()
}

/// The wired adapter, if the host gave one.
pub fn wired() -> Option<&'static dyn Platform> {
    WIRED.get().copied()
}

/// Transifex's API, version 3, for one resource.
pub struct Transifex {
    egress: Egress,
    token: String,
    organization: String,
    project: String,
    resource: String,
}

impl std::fmt::Debug for Transifex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Transifex")
            .field("organization", &self.organization)
            .field("project", &self.project)
            .field("resource", &self.resource)
            .finish()
    }
}

impl Transifex {
    pub fn at(
        egress: Egress,
        token: &str,
        organization: &str,
        project: &str,
        resource: &str,
    ) -> Self {
        Self {
            egress,
            token: token.to_string(),
            organization: organization.to_string(),
            project: project.to_string(),
            resource: resource.to_string(),
        }
    }

    fn ready(&self) -> Result<()> {
        if self.token.trim().is_empty()
            || self.organization.trim().is_empty()
            || self.project.trim().is_empty()
            || self.resource.trim().is_empty()
        {
            Err(AppError::new("transifex.keys_missing"))
        } else {
            Ok(())
        }
    }

    fn resource_id(&self) -> String {
        format!(
            "o:{}:p:{}:r:{}",
            self.organization.trim(),
            self.project.trim(),
            self.resource.trim()
        )
    }

    fn headers(&self) -> Vec<(String, String)> {
        vec![
            ("authorization".into(), format!("Bearer {}", self.token)),
            ("accept".into(), "application/vnd.api+json".into()),
            ("content-type".into(), "application/vnd.api+json".into()),
        ]
    }

    fn pull_url(&self, language: &str) -> String {
        format!(
            "https://rest.api.transifex.com/resource_translations?filter%5Bresource%5D={}&filter%5Blanguage%5D={}&include=resource_string",
            query_value(&self.resource_id()),
            query_value(&format!("l:{language}")),
        )
    }
}

impl Platform for Transifex {
    fn pull<'a>(
        &'a self,
        language: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<String>> + Send + 'a>> {
        Box::pin(async move {
            self.ready()?;
            let answer = self
                .egress
                .call("GET", &self.pull_url(language), self.headers(), Vec::new())
                .await?;
            let body = taken(&answer)?;
            po_of(body, language)
        })
    }

    fn push<'a>(
        &'a self,
        language: &'a str,
        po: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            self.ready()?;
            let body = serde_json::to_vec(&serde_json::json!({
                "data": {
                    "attributes": {
                        "content": po,
                        "content_encoding": "text",
                        "file_type": "default",
                    },
                    "relationships": {
                        "language": { "data": { "type": "languages", "id": format!("l:{language}") } },
                        "resource": { "data": { "type": "resources", "id": self.resource_id() } },
                    }
                }
            }))
            .map_err(|_| AppError::new("transifex.bad_answer"))?;
            let answer = self
                .egress
                .call(
                    "POST",
                    "https://rest.api.transifex.com/resource_translations_async_uploads",
                    self.headers(),
                    body,
                )
                .await?;
            taken(&answer)?;
            Ok(())
        })
    }
}

fn query_value(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | ':' => out.push(ch),
            _ => {
                let mut buf = [0; 4];
                for byte in ch.encode_utf8(&mut buf).bytes() {
                    out.push_str(&format!("%{byte:02X}"));
                }
            }
        }
    }
    out
}

fn taken(answer: &Answer) -> Result<&[u8]> {
    if (200..300).contains(&answer.status) {
        Ok(&answer.body)
    } else {
        Err(AppError::new("transifex.refused").with("status", answer.status.to_string()))
    }
}

/// A PO file of the translations whose resource string named a key. A
/// translation with no key is left out: a key is never invented.
fn po_of(body: &[u8], language: &str) -> Result<String> {
    let value: Value =
        serde_json::from_slice(body).map_err(|_| AppError::new("transifex.bad_answer"))?;
    let mut keys = BTreeMap::new();
    for row in value
        .get("included")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = row.get("id").and_then(Value::as_str).unwrap_or("");
        let key = row
            .pointer("/attributes/key")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !id.is_empty() && !key.is_empty() {
            keys.insert(id.to_string(), key.to_string());
        }
    }
    let data = value
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| AppError::new("transifex.bad_answer"))?;
    let mut words = BTreeMap::new();
    for row in data {
        let string_id = row
            .pointer("/relationships/resource_string/data/id")
            .and_then(Value::as_str)
            .unwrap_or("");
        let text = row
            .pointer("/attributes/strings/other")
            .and_then(Value::as_str)
            .unwrap_or("");
        let Some(key) = keys.get(string_id) else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        words.insert(key.clone(), text.to_string());
    }
    Ok(crate::po::to_po("transifex", language, &words))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egress::{Deliver, Outgoing, Resolve};
    use std::net::Ipv4Addr;
    use std::sync::{Arc, Mutex};

    const PULL: &str = r#"{
        "data": [
            {
                "type": "resource_translations",
                "id": "t1",
                "attributes": { "strings": { "other": "Merhaba {name}" } },
                "relationships": { "resource_string": { "data": { "type": "resource_strings", "id": "s1" } } }
            },
            {
                "type": "resource_translations",
                "id": "t2",
                "attributes": { "strings": { "other": "invented" } },
                "relationships": { "resource_string": { "data": { "type": "resource_strings", "id": "missing" } } }
            }
        ],
        "included": [
            { "type": "resource_strings", "id": "s1", "attributes": { "key": "partners.hello" } }
        ]
    }"#;

    fn fake_server(status: u16, answer: &'static str, seen: Arc<Mutex<Vec<Outgoing>>>) -> Egress {
        let resolve: Resolve =
            Arc::new(|_| Box::pin(async { Ok(vec![Ipv4Addr::new(93, 184, 216, 34).into()]) }));
        let send: Deliver = Arc::new(move |outgoing| {
            let body = if outgoing.method == "GET" {
                answer.as_bytes().to_vec()
            } else {
                br#"{"data":{"id":"up1"}}"#.to_vec()
            };
            let status = if outgoing.method == "GET" {
                status
            } else {
                202
            };
            seen.lock().expect("seen").push(outgoing);
            Box::pin(async move { Ok(Answer { status, body }) })
        });
        Egress::stand_in(resolve, send)
    }

    fn adapter(egress: Egress) -> Transifex {
        Transifex::at(egress, "token-1", "yerly", "xlarge", "words")
    }

    #[tokio::test]
    async fn a_pull_reads_the_keyed_translation_and_a_push_sends_the_po() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let platform = adapter(fake_server(200, PULL, seen.clone()));
        let po = platform.pull("tr").await?;
        assert!(po.contains("partners.hello"), "{po}");
        assert!(po.contains("Merhaba {name}"), "{po}");
        assert!(!po.contains("invented"), "{po}");
        platform.push("tr", &po).await?;
        let calls = seen.lock().expect("seen");
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].method, "GET");
        assert_eq!(calls[0].host, "rest.api.transifex.com");
        assert!(calls[0].url.contains("l:tr"), "{}", calls[0].url);
        assert!(
            calls[0].url.contains("o:yerly:p:xlarge:r:words"),
            "{}",
            calls[0].url
        );
        assert!(
            calls[0]
                .headers
                .iter()
                .any(|(name, value)| { name == "authorization" && value == "Bearer token-1" })
        );
        assert!(
            calls[0]
                .headers
                .iter()
                .any(|(name, value)| { name == "accept" && value == "application/vnd.api+json" })
        );
        assert_eq!(calls[1].method, "POST");
        assert!(calls[1].url.contains("resource_translations_async_uploads"));
        let body = String::from_utf8_lossy(&calls[1].body);
        assert!(body.contains("partners.hello"), "{body}");
        assert!(body.contains("\"content_encoding\":\"text\""), "{body}");
        assert!(body.contains("l:tr"), "{body}");
        assert!(body.contains("o:yerly:p:xlarge:r:words"), "{body}");
        Ok(())
    }

    #[tokio::test]
    async fn a_missing_key_refuses_before_any_call() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let platform = Transifex::at(
            fake_server(200, PULL, seen.clone()),
            "",
            "yerly",
            "xlarge",
            "words",
        );
        let refused = platform.pull("tr").await;
        assert_eq!(refused.expect_err("no key").code, "transifex.keys_missing");
        assert!(seen.lock().expect("seen").is_empty());
    }

    #[tokio::test]
    async fn a_refusal_and_a_bad_answer_are_the_platform_s_words() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let refused = adapter(fake_server(422, PULL, seen.clone()))
            .pull("de")
            .await;
        assert_eq!(refused.expect_err("refused").code, "transifex.refused");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let bad = adapter(fake_server(200, "not-json", seen)).pull("en").await;
        assert_eq!(bad.expect_err("bad").code, "transifex.bad_answer");
    }
}
