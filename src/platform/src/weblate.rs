//! A Weblate adapter behind the translation platform's port (spec 210, step 9).
//!
//! The same [`Platform`](crate::transifex::Platform) as the Transifex adapter:
//! pull one language as a PO file, push one back. The host wires one of the
//! two; with no Weblate settings nothing is wired here and the product answers
//! as before (`transifex.keys_missing`).
//!
//! The calls, measured on the Weblate 2026.12 ("latest") REST API docs,
//! 2026-11-29, read through a web search of docs.weblate.org/en/latest/api.html
//! (the page itself could not be fetched from this sandbox, so the shapes
//! below are the docs as the search quoted them):
//!
//! - download: `GET {base}/api/translations/{project}/{component}/{language}/file/`,
//!   with `?format=po` so a component kept in another format still answers a
//!   PO file. The body is the file.
//! - upload: `POST` to the same address, `multipart/form-data` with the file in
//!   the field `file` and the import in `method` (`translate`, `approve`,
//!   `suggest`, `fuzzy`, `replace`; `source` and `add` are not a translation's
//!   push and are not offered). `conflicts` is left to the server's default.
//! - the token: `Authorization: Token <token>` (`Bearer` is also accepted).
//!
//! A self-hosted Weblate is still called through [`crate::egress`]: `https`
//! only, port 443 only, never a private address, no redirects. Its settings
//! are the operator's: `XLARGE_WEBLATE_URL`, `XLARGE_WEBLATE_PROJECT`,
//! `XLARGE_WEBLATE_COMPONENT`, `XLARGE_WEBLATE_METHOD` (`translate` when unset)
//! and the token as a file, `XLARGE_WEBLATE_TOKEN_FILE`, never as a variable of
//! its own (as the SMTP URL is, `mail.rs`). The token is never written to a
//! log, an error or the chain.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use crate::egress::{self, Answer, Egress};
use crate::error::{AppError, Result};
use crate::transifex::Platform;

/// The server's address, as `https://weblate.example.com`; a path under it is allowed.
pub const URL: &str = "XLARGE_WEBLATE_URL";
/// The project's slug.
pub const PROJECT: &str = "XLARGE_WEBLATE_PROJECT";
/// The component's slug.
pub const COMPONENT: &str = "XLARGE_WEBLATE_COMPONENT";
/// A file holding the API token.
pub const TOKEN_FILE: &str = "XLARGE_WEBLATE_TOKEN_FILE";
/// How an upload is imported: `translate` unless set.
pub const METHOD: &str = "XLARGE_WEBLATE_METHOD";

/// How Weblate imports a pushed file: the upload's `method` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Added as translations.
    Translate,
    /// Added as approved translations; the token needs "Review strings".
    Approve,
    /// Added as suggestions.
    Suggest,
    /// Added as translations needing edit.
    Fuzzy,
    /// The file replaces the translation's file.
    Replace,
}

impl Method {
    pub fn parse(text: &str) -> Result<Self> {
        match text.trim() {
            "" | "translate" => Ok(Self::Translate),
            "approve" => Ok(Self::Approve),
            "suggest" => Ok(Self::Suggest),
            "fuzzy" => Ok(Self::Fuzzy),
            "replace" => Ok(Self::Replace),
            _ => Err(AppError::new("weblate.keys_missing").on_field("method")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Translate => "translate",
            Self::Approve => "approve",
            Self::Suggest => "suggest",
            Self::Fuzzy => "fuzzy",
            Self::Replace => "replace",
        }
    }
}

/// Weblate's REST API, for one component.
pub struct Weblate {
    /// `None`: the process egress, read at each call, so wiring this at start
    /// never freezes the egress before a test's stand-in is in place.
    egress: Option<Egress>,
    token: String,
    base: String,
    project: String,
    component: String,
    method: Method,
}

impl std::fmt::Debug for Weblate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Weblate")
            .field("base", &self.base)
            .field("project", &self.project)
            .field("component", &self.component)
            .field("method", &self.method)
            .finish()
    }
}

impl Weblate {
    pub fn at(egress: Egress, token: &str, base: &str, project: &str, component: &str) -> Self {
        Self {
            egress: Some(egress),
            token: token.to_string(),
            base: base.to_string(),
            project: project.to_string(),
            component: component.to_string(),
            method: Method::Translate,
        }
    }

    /// The same adapter, pushing with another import method.
    #[must_use]
    pub fn with_method(mut self, method: Method) -> Self {
        self.method = method;
        self
    }

    fn egress(&self) -> Egress {
        self.egress.clone().unwrap_or_else(egress::current)
    }

    fn ready(&self) -> Result<()> {
        if self.token.trim().is_empty()
            || self.base.trim().is_empty()
            || self.project.trim().is_empty()
            || self.component.trim().is_empty()
        {
            Err(AppError::new("weblate.keys_missing"))
        } else {
            Ok(())
        }
    }

    fn headers(&self) -> Vec<(String, String)> {
        vec![(
            "authorization".into(),
            format!("Token {}", self.token.trim()),
        )]
    }

    fn file_url(&self, language: &str) -> String {
        format!(
            "{}/api/translations/{}/{}/{}/file/",
            self.base.trim().trim_end_matches('/'),
            segment(self.project.trim()),
            segment(self.component.trim()),
            segment(language),
        )
    }
}

impl Platform for Weblate {
    fn pull<'a>(
        &'a self,
        language: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<String>> + Send + 'a>> {
        Box::pin(async move {
            self.ready()?;
            let url = format!("{}?format=po", self.file_url(language));
            let answer = self
                .egress()
                .call("GET", &url, self.headers(), Vec::new())
                .await?;
            let body = taken(&answer)?;
            String::from_utf8(body.to_vec()).map_err(|_| AppError::new("weblate.bad_answer"))
        })
    }

    fn push<'a>(
        &'a self,
        language: &'a str,
        po: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            self.ready()?;
            let boundary = boundary_for(po);
            let body = upload_body(&boundary, self.method, language, po);
            let mut headers = self.headers();
            headers.push((
                "content-type".into(),
                format!("multipart/form-data; boundary={boundary}"),
            ));
            let answer = self
                .egress()
                .call("POST", &self.file_url(language), headers, body)
                .await?;
            taken(&answer)?;
            Ok(())
        })
    }
}

/// A path segment: what is not unreserved is percent-encoded, so a slug or a
/// language cannot add a segment of its own.
fn segment(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// A multipart boundary the file does not contain: drawn from the file's own
/// hash, and lengthened in the unlikely case it does.
fn boundary_for(po: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut boundary = format!(
        "xlarge-{}",
        hex::encode(&Sha256::digest(po.as_bytes())[..12])
    );
    while po.contains(&boundary) {
        boundary.push('x');
    }
    boundary
}

/// The documented upload: the import method, then the file.
fn upload_body(boundary: &str, method: Method, language: &str, po: &str) -> Vec<u8> {
    let name: String = language
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '@'))
        .collect();
    let mut body = String::new();
    body.push_str(&format!("--{boundary}\r\n"));
    body.push_str("Content-Disposition: form-data; name=\"method\"\r\n\r\n");
    body.push_str(method.as_str());
    body.push_str("\r\n");
    body.push_str(&format!("--{boundary}\r\n"));
    body.push_str(&format!(
        "Content-Disposition: form-data; name=\"file\"; filename=\"{name}.po\"\r\n"
    ));
    body.push_str("Content-Type: text/x-gettext-translation\r\n\r\n");
    body.push_str(po);
    body.push_str("\r\n");
    body.push_str(&format!("--{boundary}--\r\n"));
    body.into_bytes()
}

/// A 2xx answer's body, or the refusal in Weblate's words. The token is never
/// in it: only the status is kept.
fn taken(answer: &Answer) -> Result<&[u8]> {
    let code = match answer.status {
        200..=299 => return Ok(&answer.body),
        401 | 403 => "weblate.token_refused",
        404 => "weblate.not_found",
        429 => "weblate.rate_limited",
        _ => "weblate.refused",
    };
    Err(AppError::new(code).with("status", answer.status.to_string()))
}

/// The operator's settings, as the environment gave them.
#[derive(Default)]
pub struct Settings {
    pub url: Option<String>,
    pub project: Option<String>,
    pub component: Option<String>,
    pub token_file: Option<String>,
    pub method: Option<String>,
}

impl Settings {
    fn from_env() -> Self {
        Self {
            url: std::env::var(URL).ok(),
            project: std::env::var(PROJECT).ok(),
            component: std::env::var(COMPONENT).ok(),
            token_file: std::env::var(TOKEN_FILE).ok(),
            method: std::env::var(METHOD).ok(),
        }
    }
}

/// A Weblate the settings name, or `None` when they name none: then nothing is
/// chosen and the platform port stays as it was. Settings that name half of
/// one are said once in the log, by variable and never by value, and choose
/// nothing.
pub fn chosen(settings: Settings, egress: Option<Egress>) -> Option<Weblate> {
    let given = |value: Option<String>| value.filter(|text| !text.trim().is_empty());
    let url = given(settings.url);
    let project = given(settings.project);
    let component = given(settings.component);
    let token_file = given(settings.token_file);
    if url.is_none() && project.is_none() && component.is_none() && token_file.is_none() {
        return None;
    }
    let (Some(url), Some(project), Some(component), Some(token_file)) =
        (url, project, component, token_file)
    else {
        tracing::error!(
            variables = "XLARGE_WEBLATE_URL, _PROJECT, _COMPONENT, _TOKEN_FILE",
            "Weblate is set up only in part; the translation platform is not wired"
        );
        return None;
    };
    if egress::check_https(&url).is_err() {
        tracing::error!(
            variable = URL,
            "the Weblate address is not https on port 443; the translation platform is not wired"
        );
        return None;
    }
    let Ok(method) = Method::parse(settings.method.as_deref().unwrap_or("")) else {
        tracing::error!(
            variable = METHOD,
            "the Weblate import method is not one of translate, approve, suggest, fuzzy, replace"
        );
        return None;
    };
    let token = match std::fs::read_to_string(token_file.trim()) {
        Ok(text) if !text.trim().is_empty() => text.trim().to_string(),
        _ => {
            tracing::error!(
                variable = TOKEN_FILE,
                "the Weblate token file is missing or empty; the translation platform is not wired"
            );
            return None;
        }
    };
    Some(Weblate {
        egress,
        token,
        base: url.trim().to_string(),
        project: project.trim().to_string(),
        component: component.trim().to_string(),
        method,
    })
}

static FROM_ENV: OnceLock<Option<Weblate>> = OnceLock::new();

/// The host calls this once at start. With Weblate set up it is wired as the
/// translation platform; with nothing set nothing is wired, and a platform
/// the host wired some other way stays.
pub fn wire_from_env() -> bool {
    match FROM_ENV.get_or_init(|| chosen(Settings::from_env(), None)) {
        Some(weblate) => crate::transifex::stand_in(weblate),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egress::{Deliver, Outgoing, Resolve};
    use crate::transifex::Transifex;
    use std::collections::BTreeMap;
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::{Arc, Mutex};

    const TOKEN: &str = "wlp_fake-test-token-1";
    const BASE: &str = "https://weblate.example.com";

    const PO: &str = "msgid \"\"\nmsgstr \"\"\n\"Language: tr\\n\"\n\nmsgid \"partners.hello\"\nmsgstr \"Merhaba {name}\"\n";

    type Seen = Arc<Mutex<Vec<Outgoing>>>;

    /// A Weblate in this process: a pull answers `stored`, a push stores the
    /// uploaded file's part, and every call is kept.
    fn fake_weblate(
        status: u16,
        address: IpAddr,
        stored: Arc<Mutex<String>>,
        seen: Seen,
    ) -> Egress {
        let resolve: Resolve = Arc::new(move |_| Box::pin(async move { Ok(vec![address]) }));
        let send: Deliver = Arc::new(move |outgoing| {
            let body = if outgoing.method == "GET" {
                stored.lock().expect("stored").clone().into_bytes()
            } else {
                if let Some(file) = file_part(&outgoing.body) {
                    *stored.lock().expect("stored") = file;
                }
                br#"{"not_found":0,"skipped":0,"accepted":1,"total":1,"result":true,"count":1}"#
                    .to_vec()
            };
            seen.lock().expect("seen").push(outgoing);
            Box::pin(async move { Ok(Answer { status, body }) })
        });
        Egress::stand_in(resolve, send)
    }

    fn nowhere() -> Egress {
        Egress::stand_in(
            Arc::new(|_| Box::pin(async { Ok(Vec::new()) })),
            Arc::new(|_| Box::pin(async { Err(AppError::new("never")) })),
        )
    }

    fn public() -> IpAddr {
        Ipv4Addr::new(93, 184, 216, 34).into()
    }

    /// The text of the upload's `file` part.
    fn file_part(body: &[u8]) -> Option<String> {
        let text = String::from_utf8_lossy(body);
        let start = text.find("name=\"file\"")?;
        let after = &text[start..];
        let content = after.find("\r\n\r\n")? + 4;
        let rest = &after[content..];
        let end = rest.rfind("\r\n--")?;
        Some(rest[..end].to_string())
    }

    fn adapter(egress: Egress) -> Weblate {
        Weblate::at(egress, TOKEN, BASE, "xlarge", "partners")
    }

    fn holding(po: &str) -> (Arc<Mutex<String>>, Seen) {
        (
            Arc::new(Mutex::new(po.to_string())),
            Arc::new(Mutex::new(Vec::new())),
        )
    }

    fn has_token_header(call: &Outgoing) -> bool {
        call.headers
            .iter()
            .any(|(name, value)| name == "authorization" && *value == format!("Token {TOKEN}"))
    }

    #[tokio::test]
    async fn a_weblate_pull_asks_the_file_with_the_token_and_returns_the_po_unchanged() -> Result<()>
    {
        let (stored, seen) = holding(PO);
        let platform = adapter(fake_weblate(200, public(), stored, seen.clone()));
        let po = platform.pull("tr").await?;
        assert_eq!(po, PO);
        let calls = seen.lock().expect("seen");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].method, "GET");
        assert_eq!(calls[0].host, "weblate.example.com");
        assert_eq!(
            calls[0].url,
            "https://weblate.example.com/api/translations/xlarge/partners/tr/file/?format=po"
        );
        assert!(has_token_header(&calls[0]), "no token header");
        Ok(())
    }

    #[tokio::test]
    async fn a_weblate_push_sends_the_po_as_the_documented_upload_with_the_chosen_method()
    -> Result<()> {
        let (stored, seen) = holding("");
        let platform = adapter(fake_weblate(200, public(), stored.clone(), seen.clone()))
            .with_method(Method::Suggest);
        platform.push("tr", PO).await?;
        {
            let calls = seen.lock().expect("seen");
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].method, "POST");
            assert_eq!(
                calls[0].url,
                "https://weblate.example.com/api/translations/xlarge/partners/tr/file/"
            );
            assert!(has_token_header(&calls[0]), "no token header");
            let content_type = calls[0]
                .headers
                .iter()
                .find(|(name, _)| name == "content-type")
                .map(|(_, value)| value.clone())
                .unwrap_or_default();
            let boundary = content_type
                .strip_prefix("multipart/form-data; boundary=")
                .expect("a multipart upload");
            let body = String::from_utf8_lossy(&calls[0].body);
            assert!(body.starts_with(&format!("--{boundary}\r\n")), "{body}");
            assert!(body.ends_with(&format!("--{boundary}--\r\n")), "{body}");
            assert!(
                body.contains("Content-Disposition: form-data; name=\"method\"\r\n\r\nsuggest\r\n"),
                "{body}"
            );
            assert!(
                body.contains(
                    "Content-Disposition: form-data; name=\"file\"; filename=\"tr.po\"\r\n"
                ),
                "{body}"
            );
            assert_eq!(*stored.lock().expect("stored"), PO);
        }
        // With no method chosen, the upload translates.
        let (stored, seen) = holding("");
        adapter(fake_weblate(200, public(), stored, seen.clone()))
            .push("de", PO)
            .await?;
        let body = String::from_utf8_lossy(&seen.lock().expect("seen")[0].body).to_string();
        assert!(
            body.contains("name=\"method\"\r\n\r\ntranslate\r\n"),
            "{body}"
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_weblate_refusal_is_a_clear_code_with_no_token_in_it() {
        for (status, code) in [
            (401, "weblate.token_refused"),
            (403, "weblate.token_refused"),
            (404, "weblate.not_found"),
            (429, "weblate.rate_limited"),
            (500, "weblate.refused"),
        ] {
            for pushing in [false, true] {
                let (stored, seen) = holding(PO);
                let platform = adapter(fake_weblate(status, public(), stored, seen));
                let err = if pushing {
                    platform.push("tr", PO).await.expect_err("refused")
                } else {
                    platform.pull("tr").await.map(|_| ()).expect_err("refused")
                };
                assert_eq!(err.code, code, "{status}");
                let said = format!(
                    "{err:?} {}",
                    serde_json::to_string(&err).expect("an error serializes")
                );
                assert!(!said.contains("test-token"), "{said}");
            }
        }
        let shown = format!("{:?}", adapter(nowhere()));
        assert!(!shown.contains("test-token"), "{shown}");
    }

    #[tokio::test]
    async fn a_weblate_address_egress_refuses_is_never_called() {
        let private: IpAddr = Ipv4Addr::new(10, 0, 0, 7).into();
        for (base, address, code) in [
            ("http://weblate.example.com", public(), "egress.https_only"),
            (
                "https://weblate.example.com:8443",
                public(),
                "egress.port_443_only",
            ),
            (
                "https://weblate.example.com",
                private,
                "egress.address_refused",
            ),
            ("https://192.168.1.20", public(), "egress.address_refused"),
            ("https://[::1]", public(), "egress.address_refused"),
        ] {
            let (stored, seen) = holding(PO);
            let platform = Weblate::at(
                fake_weblate(200, address, stored, seen.clone()),
                TOKEN,
                base,
                "xlarge",
                "partners",
            );
            let pulled = platform.pull("tr").await.map(|_| ()).expect_err(base);
            assert_eq!(pulled.code, code, "{base}");
            let pushed = platform.push("tr", PO).await.expect_err(base);
            assert_eq!(pushed.code, code, "{base}");
            assert!(seen.lock().expect("seen").is_empty(), "{base} was called");
        }
        // A missing token or slug refuses before any call, too.
        let (stored, seen) = holding(PO);
        let unset = Weblate::at(
            fake_weblate(200, public(), stored, seen.clone()),
            " ",
            BASE,
            "xlarge",
            "partners",
        );
        assert_eq!(
            unset.pull("tr").await.expect_err("no token").code,
            "weblate.keys_missing"
        );
        assert!(seen.lock().expect("seen").is_empty());
    }

    #[tokio::test]
    async fn a_po_round_trips_through_weblate_and_keeps_its_placeholders() -> Result<()> {
        let english = vec![crate::po::ModuleWords {
            module: "partners".into(),
            words: BTreeMap::from([
                ("partners.hello".into(), "Hello {name}".into()),
                (
                    "partners.owed".into(),
                    "{name} owes {amount} since {date}".into(),
                ),
                ("partners.quote".into(), "Say \"hi\" to {name}".into()),
            ]),
        }];
        // turkish-on-purpose: a real translation, its holes moved, is what the round trip carries.
        let turkish = BTreeMap::from([
            ("partners.hello".to_string(), "Merhaba {name}".to_string()),
            (
                "partners.owed".to_string(),
                "{date} tarihinden beri {name} {amount} borçlu".to_string(),
            ),
            (
                "partners.quote".to_string(),
                "{name} için \"selam\" de".to_string(),
            ),
        ]);
        let exported = crate::po::to_po("partners", "tr", &turkish);
        let (stored, seen) = holding("");
        let platform = adapter(fake_weblate(200, public(), stored, seen));
        platform.push("tr", &exported).await?;
        let pulled = platform.pull("tr").await?;
        assert_eq!(pulled, exported);
        let entries = crate::po::parse_po(&pulled)?;
        assert_eq!(entries.len(), turkish.len());
        for (key, value) in &entries {
            assert_eq!(
                crate::po::placeholders(value),
                crate::po::placeholders(&turkish[key]),
                "{key}"
            );
        }
        let mut modules = vec![crate::po::ModuleWords {
            module: "partners".into(),
            words: turkish.clone(),
        }];
        // The import's own placeholder check passes, and nothing changed.
        assert_eq!(crate::po::apply(&mut modules, &english, &entries)?, 0);
        assert_eq!(modules[0].words, turkish);
        Ok(())
    }

    #[test]
    fn with_no_weblate_settings_nothing_is_chosen_and_transifex_stays() {
        assert!(chosen(Settings::default(), None).is_none());
        let blank = Settings {
            url: Some(" ".into()),
            project: Some(String::new()),
            ..Settings::default()
        };
        assert!(chosen(blank, None).is_none());
        // Half a Weblate chooses nothing either.
        let half = Settings {
            url: Some(BASE.into()),
            project: Some("xlarge".into()),
            ..Settings::default()
        };
        assert!(chosen(half, None).is_none());
        // Transifex is built as before, and both are the same port.
        let transifex = Transifex::at(nowhere(), "token-1", "yerly", "xlarge", "words");
        let weblate = adapter(nowhere());
        let ports: [&dyn Platform; 2] = [&transifex, &weblate];
        assert_eq!(ports.len(), 2);
    }

    #[test]
    fn weblate_settings_read_the_token_from_its_file_and_never_show_it() {
        let dir = std::env::temp_dir().join(format!("xlarge-weblate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let file = dir.join("token");
        std::fs::write(&file, format!("{TOKEN}\n")).expect("written");
        let settings = || Settings {
            url: Some(format!("{BASE}/")),
            project: Some("xlarge".into()),
            component: Some("partners".into()),
            token_file: Some(file.display().to_string()),
            method: Some("fuzzy".into()),
        };
        let weblate = chosen(settings(), None).expect("chosen");
        assert_eq!(weblate.token, TOKEN);
        assert_eq!(weblate.method, Method::Fuzzy);
        assert_eq!(
            weblate.file_url("pt_BR"),
            "https://weblate.example.com/api/translations/xlarge/partners/pt_BR/file/"
        );
        assert!(!format!("{weblate:?}").contains("test-token"));
        let http = Settings {
            url: Some("http://weblate.example.com".into()),
            ..settings()
        };
        assert!(chosen(http, None).is_none());
        let unknown = Settings {
            method: Some("source".into()),
            ..settings()
        };
        assert!(chosen(unknown, None).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
