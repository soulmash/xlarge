// turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
//! How to do things here: the help articles a build ships, and the search over
//! them (spec 036).
//!
//! An article is a Markdown file a module ships beside its screens, in each of
//! the product's languages, with a little TOML in front of it saying which
//! article it is, which module it belongs to and which screens it is about:
//!
//! ```text
//! +++
//! id = "partners.start"
//! module = "partners"
//! lang = "tr"
//! title = "Müşteri ve tedarikçi kaydı"
//! screens = ["partners.list", "partners.form"]
//! +++
//! A paragraph. **Bold** words.
//!
//! ## A heading
//! 1. A step
//! - A point
//! ```
//!
//! The text is turned into blocks here — headings, paragraphs, steps and
//! points, with bold words marked — and a client draws the blocks. No HTML
//! crosses: an article is the product's own words, and a client that put
//! them into a page as markup would be one stray `<` away from running them.
//!
//! The search reads the articles this process already parsed. Nothing is
//! written to a workspace's database or the platform's, so two servers of two
//! builds never disagree about what an article says, and a new build's
//! articles are searched the moment it starts. There is no second copy of the
//! text in an embedded engine (spec 154): the first ask does not keep one.
//!
//! Made for Turkish: a capital İ lowered any other way becomes an i with a
//! dot above that no stem matches, and a word typed without Turkish letters
//! ("musteri") has to find "müşteri". The text and the query are lowered here
//! the Turkish way and folded to plain letters. A Turkish word then loses its
//! suffixes ("numuneler" finds "numune", "tekliflerimi" finds "teklif"), and
//! from five letters on the root loses its last letter too, since a root
//! changes as it is inflected ("kaydı", "kaydetmek"). Each word is looked for
//! on its own. An article ranks by how many of the words it holds, then by
//! how many are in its title, then by how long the root was
//! (`turkish_as_people_type_it_finds_the_article`, thirty queries over every
//! article of the build).

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};

/// The language an article falls back to when it has not been written in the
/// one asked for.
pub const FALLBACK: &str = "en";

/// The most words of a query looked for, and the shortest. A query is a few
/// words typed into a box; a paragraph pasted into it is cut, not refused.
const MOST_WORDS: usize = 8;
const SHORTEST_WORD: usize = 3;

/// One article, in one language.
#[derive(Debug, Clone, Serialize)]
pub struct Article {
    pub id: String,
    pub lang: String,
    pub module: String,
    pub title: String,
    /// The screens it is about, by name (`partners.list`): the bubble offers
    /// it on them, and a person who may open none of them is not shown it.
    pub screens: Vec<String>,
    pub blocks: Vec<Block>,
    /// Questions a person would ask that this article answers, in their own
    /// words (spec 036, task 9): searched as the article is, and by meaning.
    /// Not shown.
    #[serde(skip)]
    pub asks: Vec<String>,
    /// The words of the blocks, for the index.
    #[serde(skip)]
    text: String,
}

/// A piece of an article, as a client draws it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    Heading {
        text: String,
    },
    Paragraph {
        spans: Vec<Span>,
    },
    /// Numbered: things done in this order.
    Steps {
        items: Vec<Vec<Span>>,
    },
    /// Not numbered.
    Points {
        items: Vec<Vec<Span>>,
    },
}

/// Words, bold or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Span {
    pub text: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub strong: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Front {
    id: String,
    module: String,
    lang: String,
    title: String,
    #[serde(default)]
    screens: Vec<String>,
    #[serde(default)]
    asks: Vec<String>,
}

/// Read one article. A file that does not start with its front matter, names
/// a language the product does not speak, or has an empty title is refused:
/// the build's own test reads every one, so this is met while writing it.
pub fn parse(source: &str) -> Result<Article> {
    let bad = |why: &str| AppError::internal("help.bad_article").with("because", why);
    let rest = source
        .strip_prefix("+++\n")
        .ok_or_else(|| bad("it does not start with +++"))?;
    let (front, body) = rest
        .split_once("\n+++\n")
        .ok_or_else(|| bad("its front matter does not end with +++"))?;
    let front: Front = toml::from_str(front).map_err(|err| bad(&err.to_string()))?;
    if !crate::i18n::LANGUAGES.contains(&front.lang.as_str()) {
        return Err(bad("it names a language the product does not speak"));
    }
    if front.title.trim().is_empty() || front.id.trim().is_empty() {
        return Err(bad("it has no id or no title"));
    }
    let blocks = blocks_of(body);
    let mut text = String::new();
    for block in &blocks {
        match block {
            Block::Heading { text: heading } => push_words(&mut text, heading),
            Block::Paragraph { spans } => spans.iter().for_each(|s| push_words(&mut text, &s.text)),
            Block::Steps { items } | Block::Points { items } => items
                .iter()
                .flatten()
                .for_each(|s| push_words(&mut text, &s.text)),
        }
    }
    for asked in &front.asks {
        push_words(&mut text, asked);
    }
    Ok(Article {
        id: front.id,
        lang: front.lang,
        module: front.module,
        title: front.title,
        screens: front.screens,
        blocks,
        asks: front.asks,
        text,
    })
}

fn push_words(into: &mut String, words: &str) {
    if !into.is_empty() {
        into.push(' ');
    }
    into.push_str(words);
}

/// The body, as blocks: a line starting `## ` is a heading, `1. ` a step,
/// `- ` a point, and lines between blank ones a paragraph.
fn blocks_of(body: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let flush = |paragraph: &mut Vec<&str>, blocks: &mut Vec<Block>| {
        if !paragraph.is_empty() {
            blocks.push(Block::Paragraph {
                spans: spans_of(&paragraph.join(" ")),
            });
            paragraph.clear();
        }
    };
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            flush(&mut paragraph, &mut blocks);
            continue;
        }
        if let Some(heading) = line
            .strip_prefix("### ")
            .or_else(|| line.strip_prefix("## "))
        {
            flush(&mut paragraph, &mut blocks);
            blocks.push(Block::Heading {
                text: heading.trim().to_string(),
            });
        } else if let Some(point) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            flush(&mut paragraph, &mut blocks);
            match blocks.last_mut() {
                Some(Block::Points { items }) => items.push(spans_of(point)),
                _ => blocks.push(Block::Points {
                    items: vec![spans_of(point)],
                }),
            }
        } else if let Some(step) = step_of(line) {
            flush(&mut paragraph, &mut blocks);
            match blocks.last_mut() {
                Some(Block::Steps { items }) => items.push(spans_of(step)),
                _ => blocks.push(Block::Steps {
                    items: vec![spans_of(step)],
                }),
            }
        } else {
            paragraph.push(line);
        }
    }
    flush(&mut paragraph, &mut blocks);
    blocks
}

/// `3. Save.` is a step; `3.5 kg` is not.
fn step_of(line: &str) -> Option<&str> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    line[digits..].strip_prefix(". ")
}

/// Bold words are between `**` and `**`; nothing else is markup.
fn spans_of(text: &str) -> Vec<Span> {
    text.split("**")
        .enumerate()
        .filter(|(_, piece)| !piece.is_empty())
        .map(|(at, piece)| Span {
            text: piece.to_string(),
            strong: at % 2 == 1,
        })
        .collect()
}

// turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
/// Text lowered the way its language lowers it. In Turkish a capital I is a
/// dotless ı and a capital İ an i; lowered any other way, "İNDİRİM" is a word
/// no stem of "indirim" matches.
pub fn lowered(lang: &str, text: &str) -> String {
    if lang != "tr" {
        return text.to_lowercase();
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            'İ' => out.push('i'),
            'I' => out.push('ı'),
            other => out.extend(other.to_lowercase()),
        }
    }
    out
}

// turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
/// Text in plain letters, as the index's `ascii` filter folds it: what a
/// person without a Turkish or German keyboard types.
fn folded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            'ç' => out.push('c'),
            'ğ' => out.push('g'),
            'ı' | 'î' => out.push('i'),
            'ö' => out.push('o'),
            'ş' => out.push('s'),
            'ü' | 'û' => out.push('u'),
            'â' | 'ä' => out.push('a'),
            'ß' => out.push_str("ss"),
            other => out.push(other),
        }
    }
    out
}

/// The words of a query worth looking for, each once, in the order typed.
fn words_of(lang: &str, query: &str) -> Vec<String> {
    let lowered = lowered(lang, query);
    let mut words: Vec<String> = Vec::new();
    for word in lowered.split(|c: char| !c.is_alphanumeric()) {
        if word.chars().count() >= SHORTEST_WORD
            && !asking_words(lang).contains(&folded(word).as_str())
            && !words.iter().any(|w| w == word)
        {
            words.push(word.to_string());
        }
        if words.len() == MOST_WORDS {
            break;
        }
    }
    words
}

// turkish-on-purpose: the words a Turkish question is asked with
/// The words a question is asked with rather than about, in plain letters:
/// "nasıl" is in every article ("Nasıl yapılır"), and a question that holds
/// it ranked every article alike, the one asked about last (measured with a
/// model in the building, spec 036).
fn asking_words(lang: &str) -> &'static [&'static str] {
    match lang {
        "tr" => &[
            "nasil",
            "nereden",
            "nerede",
            "neden",
            "niye",
            "hangi",
            "kim",
            "kimi",
            "kimin",
            "nedir",
            "icin",
            "gibi",
            "bir",
            "ile",
            "veya",
            "ben",
            "benim",
            "biz",
            "sen",
            "siz",
            "yapilir",
            "yaparim",
            "yapabilirim",
        ],
        "de" => &[
            "wie", "was", "wer", "welche", "welcher", "welches", "warum", "der", "die", "das",
            "und", "fur", "fuer", "mit", "ich", "kann", "mein", "meine", "einen", "eine",
        ],
        _ => &[
            "how", "what", "where", "who", "which", "why", "the", "and", "for", "with", "can",
            "does", "you", "your", "mine",
        ],
    }
}

/// How near two texts are in meaning: a cosine, a coordinate of a vector.
/// Never an amount of anything, never added up and never shown, which is why
/// it may be a float (`tests/numbers.rs`).
pub type Nearness = f32;

/// Which model made a vector (spec 148, part E): its name, its revision and
/// how many numbers it answers with. A vector is only compared with another
/// made by the same three, so a model can be swapped without mixing two
/// spaces, and the rows still on the old one are found and made again.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelId {
    pub name: String,
    pub revision: String,
    pub dimension: usize,
}

impl ModelId {
    pub fn new(name: impl Into<String>, revision: impl Into<String>, dimension: usize) -> Self {
        Self {
            name: name.into(),
            revision: revision.into(),
            dimension,
        }
    }

    /// The name a log line and a stored row say, revision and all.
    pub fn named(&self) -> String {
        if self.revision.is_empty() {
            self.name.clone()
        } else {
            format!("{}@{}", self.name, self.revision)
        }
    }
}

/// What turns a text into a vector whose cosine with another's says how near
/// the two are in meaning (spec 036, task 9). The server holds the model
/// (`xlarge-meaning`), or asks the meaning service on its network; the
/// platform knows only this.
pub trait Embedder: Send + Sync {
    /// A unit vector for a text.
    fn embed(&self, text: &str) -> Result<Vec<Nearness>>;

    /// A text somebody searched with, where the model was trained to read a
    /// query differently from a record (Qwen3, spec 148, part E). The same as
    /// [`embed`](Self::embed) for a model with no instruction.
    fn embed_query(&self, text: &str) -> Result<Vec<Nearness>> {
        self.embed(text)
    }

    /// The model that made the vectors. Never assumed from the length of a
    /// vector: two models can share a dimension.
    fn model(&self) -> ModelId;

    /// Several texts, in one call where the embedder has a service to ask. A
    /// record's vector; a query is asked one at a time.
    fn embed_many(&self, texts: &[&str]) -> Result<Vec<Vec<Nearness>>> {
        texts.iter().map(|text| self.embed(text)).collect()
    }

    /// Several queries, in one call where the embedder has a service to ask.
    fn embed_queries(&self, texts: &[&str]) -> Result<Vec<Vec<Nearness>>> {
        texts.iter().map(|text| self.embed_query(text)).collect()
    }
}

/// The shared meaning service on the server (spec 148, part E): one model in one
/// container, answering `POST /embed {texts:[...]}` for every XL server on the
/// network. A server started without it, or with it down, has no embedder at
/// all and searches by words alone.
pub struct RemoteEmbedder {
    client: reqwest::blocking::Client,
    url: String,
    /// One query is a person waiting at a search box: short. A batch is the
    /// background index: it may take a minute.
    query_timeout: std::time::Duration,
    batch_timeout: std::time::Duration,
    model: std::sync::RwLock<ModelId>,
}

/// A search box waits no longer than this for the service's answer.
const QUERY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// The background index may run a batch of texts for a minute.
const BATCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(serde::Deserialize)]
struct RemoteReply {
    model: String,
    #[serde(default)]
    revision: String,
    dimension: usize,
    vectors: Vec<Vec<Nearness>>,
}

/// What a text is to the model: a query is read with the model's instruction,
/// a record as it is (spec 148, part E). The service names it so that a model
/// that reads the two differently is asked the right way.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Query,
    Document,
}

impl RemoteEmbedder {
    /// Open against the service, with one small text asked as a probe: a
    /// service that is not there is answered here, at boot, and the server
    /// carries on by its words alone.
    pub fn open(url: &str) -> Result<Self> {
        Self::open_with_timeouts(url, QUERY_TIMEOUT, BATCH_TIMEOUT)
    }

    /// The same, with the two timeouts given: a test needs them short, and a
    /// probe is a query, so it waits the query's time.
    pub fn open_with_timeouts(
        url: &str,
        query_timeout: std::time::Duration,
        batch_timeout: std::time::Duration,
    ) -> Result<Self> {
        let client = reqwest::blocking::Client::builder()
            .timeout(batch_timeout)
            .build()
            .map_err(|err| AppError::internal("meaning.failed").with("because", err.to_string()))?;
        let url = url.trim().trim_end_matches('/').to_string();
        let probe = Self {
            client,
            url,
            query_timeout,
            batch_timeout,
            // Replaced by the answer below; never read in between.
            model: std::sync::RwLock::new(ModelId::new("", "", 0)),
        };
        let (model, _) = probe.ask(&["probe"], probe.query_timeout, Kind::Query)?;
        *probe.model.write().expect("the model slot") = model;
        Ok(probe)
    }

    fn ask(
        &self,
        texts: &[&str],
        timeout: std::time::Duration,
        kind: Kind,
    ) -> Result<(ModelId, Vec<Vec<Nearness>>)> {
        let body = serde_json::to_vec(&serde_json::json!({ "texts": texts, "kind": kind }))
            .map_err(|_| AppError::internal("meaning.failed"))?;
        let answer = self
            .client
            .post(format!("{}/embed", self.url))
            .timeout(timeout)
            .header("content-type", "application/json")
            .body(body)
            .send()
            .map_err(|err| AppError::internal("meaning.failed").with("because", err.to_string()))?;
        if !answer.status().is_success() {
            return Err(AppError::internal("meaning.failed")
                .with("status", answer.status().as_u16().to_string()));
        }
        let reply: RemoteReply = answer
            .json()
            .map_err(|err| AppError::internal("meaning.failed").with("because", err.to_string()))?;
        if reply.vectors.len() != texts.len()
            || reply
                .vectors
                .iter()
                .any(|vector| vector.len() != reply.dimension)
        {
            return Err(AppError::internal("meaning.failed"));
        }
        let model = ModelId::new(reply.model, reply.revision, reply.dimension);
        *self.model.write().expect("the model slot") = model.clone();
        Ok((model, reply.vectors))
    }
}

impl Embedder for RemoteEmbedder {
    fn embed(&self, text: &str) -> Result<Vec<Nearness>> {
        let (_, mut vectors) = self.ask(&[text], self.query_timeout, Kind::Document)?;
        vectors
            .pop()
            .ok_or_else(|| AppError::internal("meaning.failed"))
    }

    fn embed_query(&self, text: &str) -> Result<Vec<Nearness>> {
        let (_, mut vectors) = self.ask(&[text], self.query_timeout, Kind::Query)?;
        vectors
            .pop()
            .ok_or_else(|| AppError::internal("meaning.failed"))
    }

    fn model(&self) -> ModelId {
        self.model.read().expect("the model slot").clone()
    }

    fn embed_many(&self, texts: &[&str]) -> Result<Vec<Vec<Nearness>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        self.ask(texts, self.batch_timeout, Kind::Document)
            .map(|(_, vectors)| vectors)
    }
}

/// How the full-text list and the meaning list are merged into the one a
/// person is shown: reciprocal rank fusion, each list's rank `r` adding
/// `weight / (FUSION_K + r)`. Measured on the thirty frozen Turkish questions
/// (ADR 0034): equal weights put 17 in the first three, meaning at one and a
/// half and its first five put 18, and no setting tried put more.
const FUSION_K: Nearness = 60.0;
const MEANING_WEIGHT: Nearness = 1.5;
const MEANING_DEPTH: usize = 5;

/// Below this cosine for the nearest article, a query is taken to be about
/// nothing the articles say, and meaning adds nothing. Measured: the nearest
/// article to every one of the thirty questions was at 0.826 or more; to
/// "kediler ne yer" 0.838, to two other questions about nothing here 0.799
/// and 0.766. It keeps every real question and some unrelated ones out.
const MEANING_FLOOR: Nearness = 0.80;

/// Whether a meaning failure has already been said. One line, not one per
/// query: a service that is down stays down until somebody starts it.
static MEANING_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The vectors of every article: its title and first paragraph, and each of
/// its example questions, one vector each.
struct Meaning {
    embedder: std::sync::Arc<dyn Embedder>,
    /// (article id, language, vector).
    vectors: Vec<(String, String, Vec<Nearness>)>,
}

/// Every article of a build. Search walks these; it does not keep a second
/// index (spec 154).
pub struct Library {
    /// By id, then by language.
    articles: BTreeMap<String, HashMap<String, Article>>,
    /// Search by meaning, where the server has the model.
    meaning: Option<Meaning>,
}

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Library")
            .field("articles", &self.articles.len())
            .finish()
    }
}

impl Library {
    /// Read every article. Two articles with one id in one language are
    /// refused, as an article that does not read is.
    pub async fn open(sources: &[&str]) -> Result<Self> {
        let mut articles: BTreeMap<String, HashMap<String, Article>> = BTreeMap::new();
        for source in sources {
            let article = parse(source)?;
            let languages = articles.entry(article.id.clone()).or_default();
            if languages.contains_key(&article.lang) {
                return Err(AppError::internal("help.bad_article").with(
                    "because",
                    format!("{} is written twice in {}", article.id, article.lang),
                ));
            }
            languages.insert(article.lang.clone(), article);
        }
        Ok(Self {
            articles,
            meaning: None,
        })
    }

    /// The same, searched by meaning too: every article's title and first
    /// paragraph, and each of its example questions, turned into a vector
    /// now, so a search turns only the query into one.
    pub async fn open_with_meaning(
        sources: &[&str],
        embedder: std::sync::Arc<dyn Embedder>,
    ) -> Result<Self> {
        let mut library = Self::open(sources).await?;
        let mut units: Vec<(String, String, String)> = Vec::new();
        for article in library.every_version() {
            let first = article.blocks.iter().find_map(|block| match block {
                Block::Paragraph { spans } => Some(
                    spans
                        .iter()
                        .map(|span| span.text.as_str())
                        .collect::<Vec<_>>()
                        .join(""),
                ),
                _ => None,
            });
            units.push((
                article.id.clone(),
                article.lang.clone(),
                format!("{}. {}", article.title, first.unwrap_or_default()),
            ));
            for asked in &article.asks {
                units.push((article.id.clone(), article.lang.clone(), asked.clone()));
            }
        }
        let worker = embedder.clone();
        let vectors = tokio::task::spawn_blocking(move || {
            units
                .into_iter()
                .map(|(id, lang, text)| Ok((id, lang, worker.embed(&text)?)))
                .collect::<Result<Vec<_>>>()
        })
        .await
        .map_err(|_| AppError::internal("help.meaning_failed"))??;
        library.meaning = Some(Meaning { embedder, vectors });
        Ok(library)
    }

    /// One article in a language, or in the fallback when it has not been
    /// written in that one.
    pub fn article(&self, id: &str, lang: &str) -> Option<&Article> {
        let languages = self.articles.get(id)?;
        languages
            .get(lang)
            .or_else(|| languages.get(FALLBACK))
            .or_else(|| languages.values().next())
    }

    /// Every article, once each, in a language as far as it is written in it.
    pub fn all(&self, lang: &str) -> Vec<&Article> {
        self.articles
            .keys()
            .filter_map(|id| self.article(id, lang))
            .collect()
    }

    /// Every article in every language, for the build's own tests.
    pub fn every_version(&self) -> impl Iterator<Item = &Article> {
        self.articles.values().flat_map(HashMap::values)
    }

    /// The articles that answer a query, best first, as a person is shown
    /// them: the full-text list alone, or, where the server has the model,
    /// the full-text list and the meaning list merged (spec 036, task 9).
    pub async fn search(&self, query: &str, lang: &str) -> Result<Vec<&Article>> {
        let words = self.search_words(query, lang);
        let Some(meaning) = &self.meaning else {
            return Ok(words);
        };
        let lang = if crate::i18n::LANGUAGES.contains(&lang) {
            lang
        } else {
            FALLBACK
        };
        // The query's vector, off the threads that answer requests: a few
        // milliseconds of arithmetic. A service that has gone down, or a model
        // that fails, leaves the full-text list alone: the person still gets
        // an answer, and the line is said once.
        let embedder = meaning.embedder.clone();
        let asked = query.to_string();
        let wanted = match tokio::task::spawn_blocking(move || embedder.embed_query(&asked)).await {
            Ok(Ok(vector)) => vector,
            Ok(Err(err)) => {
                if !MEANING_FAILED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    tracing::warn!(code = %err.code, "search by meaning is off; the help is searched by its words alone");
                }
                return Ok(words);
            }
            Err(_) => {
                if !MEANING_FAILED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    tracing::warn!(
                        "search by meaning is off; the help is searched by its words alone"
                    );
                }
                return Ok(words);
            }
        };
        let mut nearest: HashMap<&str, Nearness> = HashMap::new();
        for (id, written_in, vector) in &meaning.vectors {
            if written_in != lang {
                continue;
            }
            let near: Nearness = wanted.iter().zip(vector).map(|(a, b)| a * b).sum();
            let held = nearest.entry(id.as_str()).or_insert(Nearness::MIN);
            *held = held.max(near);
        }
        let mut by_meaning: Vec<(&str, Nearness)> = nearest.into_iter().collect();
        by_meaning.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        if by_meaning
            .first()
            .is_none_or(|(_, near)| *near < MEANING_FLOOR)
        {
            by_meaning.clear();
        }
        let mut fused: HashMap<String, Nearness> = HashMap::new();
        for (rank, article) in words.iter().enumerate() {
            *fused.entry(article.id.clone()).or_default() +=
                1.0 / (FUSION_K + rank as Nearness + 1.0);
        }
        for (rank, (id, _)) in by_meaning.iter().take(MEANING_DEPTH).enumerate() {
            *fused.entry((*id).to_string()).or_default() +=
                MEANING_WEIGHT / (FUSION_K + rank as Nearness + 1.0);
        }
        let mut ranked: Vec<(String, Nearness)> = fused.into_iter().collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        Ok(ranked
            .iter()
            .filter_map(|(id, _)| self.article(id, lang))
            .collect())
    }

    // turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
    /// The articles a query's words are in, best first: the full-text half. Each word is looked for
    /// by its stem and by its plain letters; an article ranks by how many of
    /// the words it holds, then by how many of them are in its title, then by
    /// how well. The title comes before the score because an article that
    /// mentions "iade" on every line is not the one called "Müşteri
    /// iadesini kaydetmek".
    fn search_words(&self, query: &str, lang: &str) -> Vec<&Article> {
        let lang = if crate::i18n::LANGUAGES.contains(&lang) {
            lang
        } else {
            FALLBACK
        };
        let roots: Vec<String> = words_of(lang, query)
            .into_iter()
            .map(|word| root_of(lang, &word))
            .filter(|root| root.chars().count() >= SHORTEST_WORD)
            .collect();
        let mut tally: HashMap<String, (usize, usize, usize)> = HashMap::new();
        if !roots.is_empty() {
            for article in self.all(lang) {
                let title = tokens(lang, &article.title);
                let body = tokens(lang, &article.text);
                let mut words = 0usize;
                let mut in_title = 0usize;
                let mut score = 0usize;
                for root in &roots {
                    let titled = title.iter().any(|word| word_covers(word, root));
                    let held = titled || body.iter().any(|word| word_covers(word, root));
                    if !held {
                        continue;
                    }
                    words += 1;
                    in_title += usize::from(titled);
                    score += root.chars().count();
                }
                if words > 0 {
                    tally.insert(article.id.clone(), (words, in_title, score));
                }
            }
        }
        let mut ranked: Vec<(String, (usize, usize, usize))> = tally.into_iter().collect();
        // A word in the title counts twice: once for being in the article,
        // and again for saying what the article is for.
        ranked.sort_by(|a, b| {
            (b.1.0 + b.1.1)
                .cmp(&(a.1.0 + a.1.1))
                .then(b.1.1.cmp(&a.1.1))
                .then(b.1.2.cmp(&a.1.2))
                .then(a.0.cmp(&b.0))
        });
        ranked
            .iter()
            .filter_map(|(id, _)| self.article(id, lang))
            .collect()
    }
}

// turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
/// A query word brought down to the letters an article's word starts with.
///
/// Folded to plain letters first, so "faturayı" and "faturayi" are one word.
/// Turkish suffixes come off while the stem stays a word. From five letters
/// on, the last letter goes too: "kaydı" and "kaydetmek" meet at "kayd".
fn root_of(lang: &str, word: &str) -> String {
    let folded = folded(&lowered(lang, word));
    let stripped = if lang == "tr" {
        strip_turkish(&folded)
    } else {
        folded
    };
    let letters = stripped.chars().count();
    if letters >= 5 {
        stripped.chars().take(letters - 1).collect()
    } else {
        stripped
    }
}

// turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
/// Suffixes a Turkish noun or verb takes, longest first, already folded to
/// plain letters. A stem shorter than the shortest searched word is kept
/// whole instead, so "fişi" can still find "fiş" and "al" is not a stem.
fn strip_turkish(word: &str) -> String {
    const SUFFIXES: &[&str] = &[
        "lerimi", "larimi", "lerini", "larini", "lerimiz", "larimiz", "leriniz", "lariniz",
        "lerim", "larim", "lerin", "larin", "leri", "lari", "ler", "lar", "mak", "mek", "den",
        "dan", "ten", "tan", "nin", "nun", "dir", "dur", "tir", "tur", "sin", "sun", "miz", "niz",
        "yi", "yu", "si", "su", "im", "um", "in", "un", "mi", "mu", "di", "du", "ti", "tu", "i",
        "u",
    ];
    let mut stem = word.to_string();
    for _ in 0..3 {
        let letters = stem.chars().count();
        let next = SUFFIXES.iter().find_map(|suffix| {
            let cut = suffix.chars().count();
            (letters > cut && letters - cut >= SHORTEST_WORD && stem.ends_with(suffix))
                .then(|| stem.chars().take(letters - cut).collect())
        });
        match next {
            Some(shorter) => stem = shorter,
            None => break,
        }
    }
    stem
}

// turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
/// Whether an article's word is the query's root, or either one starts the
/// other. "fatur" finds "fatura"; "numune" finds "numuneler".
fn word_covers(word: &str, root: &str) -> bool {
    word.starts_with(root) || root.starts_with(word)
}

/// The words of an article's title or body, folded the way a query is.
fn tokens(lang: &str, text: &str) -> Vec<String> {
    folded(&lowered(lang, text))
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= SHORTEST_WORD)
        .map(str::to_string)
        .collect()
}

/// What YerlyBot answered from the articles (spec 036): its words, and the
/// articles it used; or that the articles do not answer the question, which
/// the bubble turns into an offer to write to the team.
#[derive(Debug, Clone, Serialize)]
pub struct Answer {
    pub covered: bool,
    pub text: Option<String>,
    /// The articles it named, by id and title.
    pub used: Vec<serde_json::Value>,
}

/// What the model is told it is. The articles are its only source; it names
/// those it used, and says so when they do not answer.
const INSTRUCTIONS: &str = "You are YerlyBot, the help in the corner of XL, a business and \
laboratory product. Answer the person's question only from the help articles you are given, \
in the language named, in a few plain sentences, directly and without thinking aloud. End \
the answer with the id of every article you used, each in square brackets, like \
[sales.quote], and do not write the ids or the word article anywhere else. Never name a \
screen, a button or a rule the articles do not name. If the articles do not answer the \
question, answer with exactly NOT_COVERED and nothing else.";

/// What a model that thinks before it answers wrote before its answer: a
/// model in the building may (measured on Qwen3, spec 036), and the person is
/// shown the answer alone.
pub(crate) fn without_thinking(said: &str) -> &str {
    match said.rfind("</think>") {
        Some(at) => &said[at + "</think>".len()..],
        None => said,
    }
}

/// What a model says when the articles do not answer.
const NOT_COVERED: &str = "NOT_COVERED";

/// The most articles a question is answered from.
pub const MOST_ARTICLES: usize = 3;

/// The language's name, for the model.
fn language_name(lang: &str) -> &'static str {
    match lang {
        "tr" => "Turkish",
        "de" => "German",
        _ => "English",
    }
}

/// Answer a question from the articles a search found, through the
/// workspace's model (spec 036). The model is sent the question and those
/// articles, and nothing of the workspace: no row, no name, at any level.
/// A display name in the question is rewritten to a reference first; if it
/// remains, the guard refuses the call (spec 148). None found is answered
/// without a call. Without a workspace there is no name index, and only the
/// patterns run.
pub async fn answer(
    provider: &dyn crate::agents::provider::Provider,
    handle: Option<&crate::db::Handle>,
    question: &str,
    lang: &str,
    found: &[&Article],
) -> Result<Answer> {
    answer_within(
        provider,
        handle,
        question,
        lang,
        found,
        crate::db::READ_DEADLINE,
    )
    .await
}

/// Answer a question, with the name index read deadline chosen by the caller:
/// the product passes the platform's READ_DEADLINE, and a test gives the read
/// a deadline far shorter than a large index takes, so the question is proven
/// to answer after a cut read without waiting on the machine.
pub async fn answer_within(
    provider: &dyn crate::agents::provider::Provider,
    handle: Option<&crate::db::Handle>,
    question: &str,
    lang: &str,
    found: &[&Article],
    deadline: std::time::Duration,
) -> Result<Answer> {
    let found: Vec<&Article> = found.iter().take(MOST_ARTICLES).copied().collect();
    if found.is_empty() {
        return Ok(Answer {
            covered: false,
            text: None,
            used: Vec::new(),
        });
    }
    let run = match handle {
        Some(handle) => {
            let company = crate::agents::company::available(handle).await?;
            crate::agents::guard::Run::start_within(
                handle,
                crate::agents::Level::Blind,
                company,
                chrono::Utc::now(),
                deadline,
            )
            .await?
        }
        None => crate::agents::guard::Run::blank(),
    };
    // Part C: the question is the person's words. Two records with one name
    // are not sent at all — the guard refuses the question as it was written.
    let mut references = crate::agents::turn::References::for_a_run();
    let question = match crate::agents::redact::rewrite(
        run.known_names(),
        question.trim(),
        &[],
        &mut references,
    ) {
        crate::agents::redact::Rewrite::Words(words) => words,
        crate::agents::redact::Rewrite::Choose(_) => question.trim().to_string(),
    };
    let mut words = format!(
        "Answer in: {}\nQuestion: {}\n\nArticles:\n",
        language_name(lang),
        question
    );
    for article in &found {
        words.push_str(&format!(
            "\n[{}] {}\n{}\n",
            article.id, article.title, article.text
        ));
    }
    let asked = crate::agents::provider::Asked {
        instructions: INSTRUCTIONS,
        workspace: None,
        tools: Vec::new(),
        said: vec![crate::agents::provider::Said::Person { words }],
        guard: {
            // The articles are this repository's words, not a record's. The
            // question is not exempt: a display name in it is refused.
            for article in &found {
                run.allow(&article.title);
                run.allow(&article.text);
            }
            Some(run)
        },
    };
    let started = std::time::Instant::now();
    let reply = provider.reply(&asked).await;
    let took_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let reply = match reply {
        Ok(reply) => reply,
        Err(err) => {
            tracing::warn!(took_ms, code = %err.code, "a help question went unanswered");
            return Err(err);
        }
    };
    // By its shape, never its words (spec 033).
    tracing::info!(
        took_ms,
        tokens_in = reply.tokens_in,
        tokens_out = reply.tokens_out,
        "a help question was answered"
    );
    let said = reply.words.unwrap_or_default();
    let said = without_thinking(&said).trim();
    if said.is_empty() || said.contains(NOT_COVERED) {
        return Ok(Answer {
            covered: false,
            text: None,
            used: Vec::new(),
        });
    }
    let mut text = said.to_string();
    let mut used = Vec::new();
    for article in &found {
        let named = format!("[{}]", article.id);
        if text.contains(&named) {
            text = text.replace(&named, "");
            used.push(serde_json::json!({ "id": article.id, "title": article.title }));
        }
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.replace(" .", ".").replace(" ,", ",");
    // A model that answers with the article alone has said: read this one.
    let text = (!text
        .trim_matches(|c: char| c.is_ascii_punctuation() || c.is_whitespace())
        .is_empty())
    .then_some(text);
    Ok(Answer {
        covered: true,
        text,
        used,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
    const ARTICLE: &str = concat!(
        "+++\n",
        "id = \"partners.start\"\n",
        "module = \"partners\"\n",
        "lang = \"tr\"\n",
        "title = \"Müşteri kaydı\"\n",
        "screens = [\"partners.list\"]\n",
        "+++\n",
        "Bir müşteri **iki adımda** kaydedilir.\n",
        "Devamı aynı paragrafta.\n",
        "\n",
        "## Adımlar\n",
        "1. Listeyi açın.\n",
        "2. **Yeni** düğmesine basın.\n",
        "\n",
        "- Kod tekildir.\n",
        "- Ad zorunludur.\n",
    );

    // turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
    #[test]
    fn an_article_reads_as_blocks_with_its_bold_words_marked() {
        let article = parse(ARTICLE).expect("an article");
        assert_eq!(article.id, "partners.start");
        assert_eq!(article.screens, ["partners.list"]);
        assert_eq!(
            article.blocks,
            vec![
                Block::Paragraph {
                    spans: vec![
                        Span {
                            text: "Bir müşteri ".into(),
                            strong: false
                        },
                        Span {
                            text: "iki adımda".into(),
                            strong: true
                        },
                        Span {
                            text: " kaydedilir. Devamı aynı paragrafta.".into(),
                            strong: false
                        },
                    ]
                },
                Block::Heading {
                    text: "Adımlar".into()
                },
                Block::Steps {
                    items: vec![
                        vec![Span {
                            text: "Listeyi açın.".into(),
                            strong: false
                        }],
                        vec![
                            Span {
                                text: "Yeni".into(),
                                strong: true
                            },
                            Span {
                                text: " düğmesine basın.".into(),
                                strong: false
                            },
                        ],
                    ]
                },
                Block::Points {
                    items: vec![
                        vec![Span {
                            text: "Kod tekildir.".into(),
                            strong: false
                        }],
                        vec![Span {
                            text: "Ad zorunludur.".into(),
                            strong: false
                        }],
                    ]
                },
            ]
        );
    }

    // turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
    #[test]
    fn an_article_without_its_front_matter_or_in_another_language_is_refused() {
        assert!(parse("Just text").is_err());
        assert!(parse(&ARTICLE.replace("lang = \"tr\"", "lang = \"fr\"")).is_err());
        assert!(parse(&ARTICLE.replace("title = \"Müşteri kaydı\"", "title = \" \"")).is_err());
        assert!(parse(&ARTICLE.replace("screens", "sreens")).is_err());
    }

    // turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
    #[test]
    fn turkish_is_lowered_the_turkish_way() {
        assert_eq!(lowered("tr", "İNDİRİM ISIRGAN"), "indirim ısırgan");
        assert_eq!(lowered("en", "INVOICE"), "invoice");
    }

    // turkish-on-purpose: the search is made for Turkish, and these are the words it is measured on
    #[test]
    fn a_query_is_its_words_each_once_and_a_few_at_most() {
        assert_eq!(
            words_of("tr", "Müşteri, müşteri ve İNDİRİM!"),
            ["müşteri", "indirim"]
        );
        assert_eq!(words_of("tr", &"kelime ".repeat(3)), ["kelime"]);
        let many: String = (0..20).map(|n| format!("word{n} ")).collect();
        assert_eq!(words_of("en", &many).len(), MOST_WORDS);
    }

    #[test]
    fn a_numbered_step_is_not_a_number_in_a_sentence() {
        assert_eq!(step_of("3. Save."), Some("Save."));
        assert_eq!(step_of("3.5 kg is the limit"), None);
        assert_eq!(step_of("Step 3."), None);
    }
}
