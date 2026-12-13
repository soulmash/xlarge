//! Stock pictures through a port this module owns (spec 192, group D).
//!
//! A person searches a stock library, and a picture is copied into the
//! workspace's own files when they choose it. Nothing is hot-linked: the
//! document keeps the bytes, the author and the licence, and the outside
//! address is a reference rather than the picture itself.
//!
//! The first adapter is Unsplash. Without a key nothing is called at all, and
//! the stock screen says so (`documents.stock_no_key`).

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use xlarge_platform::egress::{self, Egress};
use xlarge_platform::error::{AppError, Result};

/// What a person searched for.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Wanted {
    /// What the search box holds. Empty lists nothing.
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub limit: Option<u32>,
}

/// One picture as the library describes it, with what a licence owes its
/// author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Picture {
    pub id: String,
    pub description: String,
    pub author: String,
    pub author_url: String,
    pub source_url: String,
    /// A small address a screen may show while choosing. It is never stored on
    /// the document: the chosen picture is copied, not linked.
    pub preview_url: String,
    /// The address the bytes are read from, once chosen.
    pub download_url: String,
    pub width: i64,
    pub height: i64,
    pub licence: String,
}

/// Search a stock library, read one picture and fetch its bytes. The future is
/// boxed so the host and a test can hold one implementation behind a pointer.
pub trait Search: Send + Sync {
    fn search<'a>(
        &'a self,
        text: &'a str,
        limit: u32,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Picture>>> + Send + 'a>>;

    fn photo<'a>(
        &'a self,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Picture>> + Send + 'a>>;

    fn download<'a>(
        &'a self,
        picture: &'a Picture,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + 'a>>;
}

static PORT: OnceLock<&'static dyn Search> = OnceLock::new();

/// The host or a test wires one answer. A second call is ignored.
pub fn wire(port: &'static dyn Search) {
    let _ = PORT.set(port);
}

/// The wired port, or the Unsplash adapter this build carries.
pub fn search() -> Box<dyn Search> {
    match PORT.get().copied() {
        Some(port) => Box::new(Ref(port)),
        None => Box::new(Unsplash::new()),
    }
}

struct Ref(&'static dyn Search);

impl Search for Ref {
    fn search<'a>(
        &'a self,
        text: &'a str,
        limit: u32,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Picture>>> + Send + 'a>> {
        self.0.search(text, limit)
    }

    fn photo<'a>(
        &'a self,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Picture>> + Send + 'a>> {
        self.0.photo(id)
    }

    fn download<'a>(
        &'a self,
        picture: &'a Picture,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + 'a>> {
        self.0.download(picture)
    }
}

/// Unsplash's address, and the key an operator typed for it.
pub const BASE: &str = "XLARGE_UNSPLASH";
pub const KEY: &str = "XLARGE_UNSPLASH_KEY";
pub const DEFAULT_BASE: &str = "https://api.unsplash.com";
/// Unsplash's own licence, as the attribution names it.
pub const LICENCE: &str = "Unsplash License";

/// Unsplash reached over the product's own egress. A `404` is a picture that is
/// gone and anything else outside `2xx` is a refusal.
pub struct Unsplash {
    base: String,
    key: Option<String>,
    egress: Egress,
}

impl Unsplash {
    pub fn new() -> Self {
        Self::at(
            egress::current(),
            base_from_environment(),
            key_from_environment(),
        )
    }

    pub fn at(egress: Egress, base: impl Into<String>, key: Option<String>) -> Self {
        Self {
            base: base.into().trim_end_matches('/').to_string(),
            key: key
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            egress,
        }
    }

    /// Whether a key opens. The settings screen reads this.
    pub fn key_set(&self) -> bool {
        self.key.is_some()
    }

    async fn get(&self, url: &str) -> Result<xlarge_platform::egress::Answer> {
        let Some(key) = &self.key else {
            // No call is made, and the screen says why.
            return Err(AppError::new("documents.stock_no_key"));
        };
        self.egress
            .call(
                "GET",
                url,
                vec![
                    ("accept".into(), "application/json".into()),
                    ("authorization".into(), format!("Client-ID {key}")),
                    // A generic name: this product never sends a person's own.
                    ("user-agent".into(), "xlarge-erp".into()),
                ],
                Vec::new(),
            )
            .await
    }

    async fn one(&self, url: &str) -> Result<Picture> {
        let answer = self.get(url).await?;
        if answer.status == 404 {
            return Err(AppError::new("documents.stock_not_found"));
        }
        if !(200..300).contains(&answer.status) {
            return Err(
                AppError::new("documents.stock_refused").with("status", answer.status.to_string())
            );
        }
        let photo: Photo = serde_json::from_slice(&answer.body)
            .map_err(|_| AppError::new("documents.stock_bad_answer"))?;
        Ok(photo.into_picture())
    }
}

impl Default for Unsplash {
    fn default() -> Self {
        Self::new()
    }
}

impl Search for Unsplash {
    fn search<'a>(
        &'a self,
        text: &'a str,
        limit: u32,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Picture>>> + Send + 'a>> {
        Box::pin(async move {
            if text.trim().is_empty() {
                return Ok(Vec::new());
            }
            let limit = limit.clamp(1, 30);
            let url = format!(
                "{}/search/photos?query={}&per_page={limit}&content_filter=high&order_by=relevant",
                self.base,
                encode(text.trim())
            );
            let answer = self.get(&url).await?;
            if !(200..300).contains(&answer.status) {
                return Err(AppError::new("documents.stock_refused")
                    .with("status", answer.status.to_string()));
            }
            let found: Found = serde_json::from_slice(&answer.body)
                .map_err(|_| AppError::new("documents.stock_bad_answer"))?;
            Ok(found.results.into_iter().map(Photo::into_picture).collect())
        })
    }

    fn photo<'a>(
        &'a self,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Picture>> + Send + 'a>> {
        Box::pin(async move {
            if id.trim().is_empty()
                || !id
                    .chars()
                    .all(|one| one.is_ascii_alphanumeric() || one == '-' || one == '_')
            {
                return Err(AppError::new("documents.stock_bad_id").on_field("id"));
            }
            self.one(&format!("{}/photos/{id}", self.base)).await
        })
    }

    fn download<'a>(
        &'a self,
        picture: &'a Picture,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + 'a>> {
        Box::pin(async move {
            // The bytes come from the library's own address, never from the
            // screen: a client cannot hand this action an arbitrary address.
            let answer = self
                .egress
                .call(
                    "GET",
                    &picture.download_url,
                    vec![
                        ("accept".into(), "image/*".into()),
                        ("user-agent".into(), "xlarge-erp".into()),
                    ],
                    Vec::new(),
                )
                .await?;
            if !(200..300).contains(&answer.status) || answer.body.is_empty() {
                return Err(AppError::new("documents.stock_refused")
                    .with("status", answer.status.to_string()));
            }
            Ok(answer.body)
        })
    }
}

#[derive(Deserialize)]
struct Found {
    #[serde(default)]
    results: Vec<Photo>,
}

#[derive(Deserialize)]
struct Photo {
    id: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    alt_description: Option<String>,
    #[serde(default)]
    width: i64,
    #[serde(default)]
    height: i64,
    #[serde(default)]
    urls: Urls,
    #[serde(default)]
    links: Links,
    #[serde(default)]
    user: User,
}

#[derive(Deserialize, Default)]
struct Urls {
    #[serde(default)]
    regular: String,
    #[serde(default)]
    small: String,
}

#[derive(Deserialize, Default)]
struct Links {
    #[serde(default)]
    html: String,
}

#[derive(Deserialize, Default)]
struct User {
    #[serde(default)]
    name: String,
    #[serde(default)]
    links: Links,
}

impl Photo {
    fn into_picture(self) -> Picture {
        Picture {
            description: self
                .description
                .or(self.alt_description)
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| format!("Unsplash picture {}", self.id)),
            author: self.user.name,
            author_url: self.user.links.html,
            source_url: self.links.html,
            preview_url: if self.urls.small.is_empty() {
                self.urls.regular.clone()
            } else {
                self.urls.small
            },
            download_url: self.urls.regular,
            width: self.width,
            height: self.height,
            licence: LICENCE.to_string(),
            id: self.id,
        }
    }
}

pub fn base_from_environment() -> String {
    std::env::var(BASE)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_BASE.to_string())
}

pub fn key_from_environment() -> Option<String> {
    std::env::var(KEY)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// What the stock screen is shown: whether a key opens, and what a search
/// found. Never the key.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub key_set: bool,
    pub missing_key: bool,
    pub pictures: Vec<Picture>,
}

/// Whether the screen has a key. A test may wire a fake with no key.
pub fn key_set() -> bool {
    match PORT.get() {
        Some(_) => true,
        None => key_from_environment().is_some(),
    }
}

/// The screen's search. Without a key the answer is empty and says why: no
/// call leaves the server.
pub async fn find(wanted: &Wanted) -> Result<Screen> {
    let key_set = key_set();
    if !key_set {
        return Ok(Screen {
            key_set,
            missing_key: true,
            pictures: Vec::new(),
        });
    }
    let pictures = match wanted.query.as_deref().map(str::trim) {
        Some(text) if !text.is_empty() => {
            let limit = wanted.limit.unwrap_or(12);
            search().search(text, limit).await?
        }
        _ => Vec::new(),
    };
    Ok(Screen {
        key_set,
        missing_key: false,
        pictures,
    })
}

/// What a person chose: the picture's id, and a title if they want another.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Choosing {
    /// The row's id, which is the library's picture id.
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
}

/// Copy one picture into the workspace's files and register it as a document.
///
/// The bytes are read by the adapter, never by the client, and the document
/// keeps the author and the licence in its note and the library's page as its
/// reference.
pub async fn choose(
    ctx: &xlarge_platform::context::Ctx,
    input: Choosing,
) -> Result<crate::model::Document> {
    let port = search();
    let picture = port.photo(&input.id).await?;
    let bytes = port.download(&picture).await?;
    // What the bytes are, from the bytes: a library may answer a PNG from an
    // address that names a JPEG.
    let (extension, content_type) = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        ("png", "image/png")
    } else {
        ("jpg", "image/jpeg")
    };
    let name = format!("unsplash-{}.{extension}", picture.id);
    let attached = xlarge_platform::files::attach(
        ctx.handle(),
        ctx.files(),
        ctx.tenant(),
        &ctx.principal().user,
        xlarge_platform::files::NewAttachment {
            name: &name,
            content_type,
            bytes,
            about: None,
            retention: xlarge_platform::files::Retention::Ordinary,
        },
    )
    .await?;
    let title = input
        .title
        .map(|title| title.trim().to_string())
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| picture.description.clone());
    let note = attribution(&picture);
    crate::documents::register(
        ctx,
        crate::model::NewDocument {
            title,
            category: Some("stock image".into()),
            partner: None,
            note: Some(note),
            reference: Some(picture.source_url.clone()),
            file: Some(attached.id),
            review_on: None,
        },
    )
    .await
}

/// What the note says: who made it, where it came from and under what licence.
pub fn attribution(picture: &Picture) -> String {
    format!(
        "{} — {} ({}) — {}",
        picture.author, picture.author_url, picture.source_url, picture.licence
    )
}

fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(byte));
            }
            b' ' => out.push_str("%20"),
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

    fn at(status: u16, body: &str, seen: Arc<Mutex<Vec<Outgoing>>>) -> Unsplash {
        let resolve: Resolve =
            Arc::new(|_| Box::pin(async { Ok(vec![Ipv4Addr::new(93, 184, 216, 34).into()]) }));
        let body = body.as_bytes().to_vec();
        let send: Deliver = Arc::new(move |outgoing| {
            seen.lock().expect("seen").push(outgoing);
            let body = body.clone();
            Box::pin(async move { Ok(Answer { status, body }) })
        });
        Unsplash::at(
            Egress::stand_in(resolve, send),
            DEFAULT_BASE,
            Some("k-1".into()),
        )
    }

    const FOUND: &str = r#"{"results":[{"id":"abc123","description":"A red chair","width":4000,"height":3000,
        "urls":{"regular":"https://images.example/abc123.jpg","small":"https://images.example/abc123-small.jpg"},
        "links":{"html":"https://unsplash.example/photos/abc123"},
        "user":{"name":"Ada Lens","links":{"html":"https://unsplash.example/@ada"}}}]}"#;

    #[tokio::test]
    async fn the_query_and_attribution_survive() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let port = at(200, FOUND, seen.clone());
        let found = port.search("red chair", 5).await?;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].description, "A red chair");
        assert_eq!(found[0].author, "Ada Lens");
        assert_eq!(found[0].author_url, "https://unsplash.example/@ada");
        assert_eq!(
            found[0].source_url,
            "https://unsplash.example/photos/abc123"
        );
        assert_eq!(found[0].licence, LICENCE);
        let calls = seen.lock().expect("seen");
        assert!(
            calls[0].url.contains("query=red%20chair"),
            "{}",
            calls[0].url
        );
        assert!(
            calls[0]
                .headers
                .iter()
                .any(|(name, value)| name == "authorization" && value == "Client-ID k-1"),
            "{:?}",
            calls[0].headers
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_missing_key_makes_no_call() -> Result<()> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let resolve: Resolve =
            Arc::new(|_| Box::pin(async { Ok(vec![Ipv4Addr::new(93, 184, 216, 34).into()]) }));
        let captured = seen.clone();
        let send: Deliver = Arc::new(move |outgoing| {
            captured.lock().expect("seen").push(outgoing);
            Box::pin(async {
                Ok(Answer {
                    status: 200,
                    body: b"{}".to_vec(),
                })
            })
        });
        let port = Unsplash::at(Egress::stand_in(resolve, send), DEFAULT_BASE, None);
        assert_eq!(
            port.search("red chair", 5).await.expect_err("no key").code,
            "documents.stock_no_key"
        );
        assert!(seen.lock().expect("seen").is_empty(), "no call was made");
        Ok(())
    }

    #[tokio::test]
    async fn a_refusal_is_not_an_empty_search() -> Result<()> {
        let port = at(403, "{}", Arc::new(Mutex::new(Vec::new())));
        assert_eq!(
            port.search("red chair", 5)
                .await
                .expect_err("a refusal")
                .code,
            "documents.stock_refused"
        );
        Ok(())
    }
}
