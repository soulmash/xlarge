//! The language registry (spec 210), read from `src/platform/languages.toml`.
//!
//! This file is compiled twice: into the build script, which refuses a
//! malformed registry before the crate builds and writes `LANGUAGES` from it,
//! and into the crate, which answers with it. So it names nothing but `std`
//! and `toml`.

use std::fmt;

/// Which way a language's lines run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Ltr,
    Rtl,
}

impl Direction {
    /// `ltr` or `rtl`, as `<html dir>` takes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Ltr => "ltr",
            Direction::Rtl => "rtl",
        }
    }
}

/// Whether a language is complete and reviewed, or still being worked on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Shipped,
    Beta,
}

impl Status {
    /// `shipped` or `beta`, as the registry writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Shipped => "shipped",
            Status::Beta => "beta",
        }
    }
}

/// One language of the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locale {
    /// The BCP 47 tag, as the registry writes it: `en`, `pt-BR`.
    pub tag: String,
    /// The language's name in itself.
    pub endonym: String,
    pub direction: Direction,
    /// The CLDR plural categories of its cardinal numbers.
    pub plurals: Vec<String>,
    /// Where a missing word comes from next; `None` is `en`.
    pub parent: Option<String>,
    pub status: Status,
}

/// Why a registry was refused: one sentence, naming the entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryError(pub String);

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "languages.toml: {}", self.0)
    }
}

impl std::error::Error for RegistryError {}

/// Where every chain ends, and what a reader nobody can place is answered in.
pub const ROOT: &str = "en";

const PLURALS: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// The registry: every language, in the file's order.
#[derive(Debug, Clone)]
pub struct Registry {
    locales: Vec<Locale>,
    in_every_language: Vec<String>,
}

fn refuse<T>(sentence: impl Into<String>) -> Result<T, RegistryError> {
    Err(RegistryError(sentence.into()))
}

/// Whether `tag` is a BCP 47 tag of the kind the registry writes: a
/// language of two or three letters, then subtags of one to eight letters or
/// digits, joined by `-`.
pub fn well_formed(tag: &str) -> bool {
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or_default();
    (2..=3).contains(&language.len())
        && language.bytes().all(|b| b.is_ascii_alphabetic())
        && parts.all(|part| {
            (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

fn text<'a>(entry: &'a toml::Table, key: &str, tag: &str) -> Result<&'a str, RegistryError> {
    match entry.get(key) {
        Some(toml::Value::String(value)) if !value.trim().is_empty() => Ok(value),
        Some(_) => refuse(format!("{tag}: `{key}` is not a word")),
        None => refuse(format!("{tag}: no `{key}`")),
    }
}

fn locale(entry: &toml::Value, at: usize) -> Result<Locale, RegistryError> {
    let Some(entry) = entry.as_table() else {
        return refuse(format!("language {at} is not a table"));
    };
    let tag = match entry.get("tag") {
        Some(toml::Value::String(tag)) => tag.as_str(),
        _ => return refuse(format!("language {at} has no `tag`")),
    };
    if !well_formed(tag) {
        return refuse(format!("{tag:?} is not a BCP 47 tag"));
    }
    for key in entry.keys() {
        if !matches!(
            key.as_str(),
            "tag" | "endonym" | "direction" | "plurals" | "parent" | "status"
        ) {
            return refuse(format!("{tag}: unknown key `{key}`"));
        }
    }
    let direction = match text(entry, "direction", tag)? {
        "ltr" => Direction::Ltr,
        "rtl" => Direction::Rtl,
        other => return refuse(format!("{tag}: direction {other:?} is neither ltr nor rtl")),
    };
    let status = match text(entry, "status", tag)? {
        "shipped" => Status::Shipped,
        "beta" => Status::Beta,
        other => {
            return refuse(format!(
                "{tag}: status {other:?} is neither shipped nor beta"
            ));
        }
    };
    let Some(toml::Value::Array(listed)) = entry.get("plurals") else {
        return refuse(format!("{tag}: no `plurals` list"));
    };
    let mut plurals = Vec::new();
    for category in listed {
        let Some(category) = category.as_str().filter(|c| PLURALS.contains(c)) else {
            return refuse(format!("{tag}: {category} is not a CLDR plural category"));
        };
        if plurals.iter().any(|seen| seen == category) {
            return refuse(format!("{tag}: plural {category} twice"));
        }
        plurals.push(category.to_string());
    }
    if !plurals.iter().any(|category| category == "other") {
        return refuse(format!("{tag}: plurals without `other`"));
    }
    let parent = match entry.get("parent") {
        None => None,
        Some(toml::Value::String(parent)) if well_formed(parent) => Some(parent.clone()),
        Some(other) => return refuse(format!("{tag}: parent {other} is not a tag")),
    };
    Ok(Locale {
        tag: tag.to_string(),
        endonym: text(entry, "endonym", tag)?.to_string(),
        direction,
        plurals,
        parent,
        status,
    })
}

impl Registry {
    /// Read a registry, or say the first thing wrong with it.
    pub fn parse(source: &str) -> Result<Registry, RegistryError> {
        let table: toml::Table = match source.parse() {
            Ok(table) => table,
            Err(err) => return refuse(format!("not TOML: {err}")),
        };
        for key in table.keys() {
            if !matches!(key.as_str(), "language" | "in_every_language") {
                return refuse(format!("unknown key `{key}`"));
            }
        }
        let Some(toml::Value::Array(entries)) = table.get("language") else {
            return refuse("no [[language]]");
        };
        let mut locales: Vec<Locale> = Vec::new();
        for (at, entry) in entries.iter().enumerate() {
            let locale = locale(entry, at + 1)?;
            if locales
                .iter()
                .any(|seen| seen.tag.eq_ignore_ascii_case(&locale.tag))
            {
                return refuse(format!("{} is written twice", locale.tag));
            }
            locales.push(locale);
        }
        let registry = Registry {
            locales,
            in_every_language: Vec::new(),
        };
        let Some(root) = registry.find(ROOT) else {
            return refuse(format!("no {ROOT}, where every chain ends"));
        };
        if root.parent.is_some() || root.status != Status::Shipped {
            return refuse(format!("{ROOT} is shipped and has no parent"));
        }
        for locale in &registry.locales {
            let mut seen = vec![locale.tag.as_str()];
            let mut at = locale;
            while let Some(parent) = at.parent.as_deref() {
                let Some(next) = registry.find(parent) else {
                    return refuse(format!(
                        "{}: parent {parent} is not in the registry",
                        at.tag
                    ));
                };
                if seen.iter().any(|tag| tag.eq_ignore_ascii_case(&next.tag)) {
                    return refuse(format!(
                        "{}: its parents come back to {}",
                        locale.tag, next.tag
                    ));
                }
                seen.push(&next.tag);
                at = next;
            }
        }
        let order = match table.get("in_every_language") {
            Some(toml::Value::Array(order)) => order,
            _ => return refuse("no `in_every_language` list"),
        };
        let mut in_every_language = Vec::new();
        for tag in order {
            let Some(tag) = tag.as_str() else {
                return refuse(format!("in_every_language: {tag} is not a tag"));
            };
            match registry.find(tag) {
                Some(locale) if locale.status == Status::Shipped && locale.tag == tag => {}
                _ => return refuse(format!("in_every_language: {tag} is not a shipped tag")),
            }
            if in_every_language.iter().any(|seen| seen == tag) {
                return refuse(format!("in_every_language: {tag} twice"));
            }
            in_every_language.push(tag.to_string());
        }
        if let Some(missing) = registry
            .shipped()
            .find(|locale| !in_every_language.contains(&locale.tag))
        {
            return refuse(format!("in_every_language: {} is missing", missing.tag));
        }
        Ok(Registry {
            in_every_language,
            ..registry
        })
    }

    /// Every language, in the file's order.
    pub fn locales(&self) -> &[Locale] {
        &self.locales
    }

    /// The shipped languages, in the file's order.
    pub fn shipped(&self) -> impl Iterator<Item = &Locale> {
        self.locales
            .iter()
            .filter(|locale| locale.status == Status::Shipped)
    }

    /// The shipped tags in the order a message in every language takes.
    pub fn in_every_language(&self) -> &[String] {
        &self.in_every_language
    }

    /// The language with exactly this tag, in any case.
    pub fn find(&self, tag: &str) -> Option<&Locale> {
        self.locales
            .iter()
            .find(|locale| locale.tag.eq_ignore_ascii_case(tag))
    }

    /// The root language. Parsing refused a registry without it.
    pub fn root(&self) -> &Locale {
        self.find(ROOT).expect("a parsed registry has its root")
    }

    /// The registry's language for one asked tag: the tag itself, else the
    /// tag with its last subtag cut, and so on (`de-CH` is `de` when only
    /// `de` is here; RFC 4647 lookup). `_` is read as `-`.
    pub fn resolve(&self, asked: &str) -> Option<&Locale> {
        let asked = asked.trim().replace('_', "-");
        let mut tag = asked.as_str();
        loop {
            if tag.is_empty() || tag == "*" {
                return None;
            }
            if let Some(locale) = self.find(tag) {
                return Some(locale);
            }
            let (shorter, _) = tag.rsplit_once('-')?;
            // A one-letter subtag (`x`, `u`) only introduces what follows.
            tag = match shorter.rsplit_once('-') {
                Some((before, last)) if last.len() == 1 => before,
                _ => shorter,
            };
        }
    }

    /// The tags a word for `tag` is looked up in, in order: the language,
    /// its parents, then `en`. A tag the registry does not have is resolved
    /// first; one it cannot place is `en` alone.
    pub fn chain(&self, tag: &str) -> Vec<&str> {
        let mut chain: Vec<&str> = Vec::new();
        let mut at = self.resolve(tag);
        while let Some(locale) = at {
            if chain.contains(&locale.tag.as_str()) {
                break;
            }
            chain.push(&locale.tag);
            at = locale
                .parent
                .as_deref()
                .and_then(|parent| self.find(parent));
        }
        if !chain.contains(&ROOT) {
            chain.push(ROOT);
        }
        chain
    }

    /// One word for `tag`, from the first language along its chain that has
    /// it: a word missing in `pt-BR` comes from `pt`, then `en`, and never
    /// from a language off the chain.
    pub fn word<T>(&self, tag: &str, find: impl FnMut(&str) -> Option<T>) -> Option<T> {
        self.chain(tag).into_iter().find_map(find)
    }

    /// The reader's language: the client's `x-xl-language` when it names one
    /// of the registry's, then the browser's `Accept-Language` by its
    /// q-values, then `en`.
    pub fn negotiate(&self, x_xl_language: Option<&str>, accept_language: Option<&str>) -> &Locale {
        [x_xl_language, accept_language]
            .into_iter()
            .flatten()
            .find_map(|header| self.first_asked(header))
            .unwrap_or_else(|| self.root())
    }

    /// A signed-in reader's language: the person's stored tag, then the
    /// workspace's, each resolved as an asked tag is, then `negotiate` over
    /// the device's headers, which ends in `en`.
    pub fn negotiate_signed_in(
        &self,
        person: Option<&str>,
        workspace: Option<&str>,
        x_xl_language: Option<&str>,
        accept_language: Option<&str>,
    ) -> &Locale {
        [person, workspace]
            .into_iter()
            .flatten()
            .find_map(|tag| self.resolve(tag))
            .unwrap_or_else(|| self.negotiate(x_xl_language, accept_language))
    }

    /// The first language of one header's list the registry has, the list
    /// read by q-value, highest first, and in its own order where two tie. A
    /// language at `q=0` is one the reader refuses.
    fn first_asked(&self, header: &str) -> Option<&Locale> {
        let mut asked: Vec<(u16, usize, &str)> = header
            .split(',')
            .enumerate()
            .filter_map(|(at, item)| {
                let mut parts = item.split(';');
                let tag = parts.next().unwrap_or_default().trim();
                let weight = parts
                    .find_map(|part| {
                        let part = part.trim();
                        part.strip_prefix("q=").or_else(|| part.strip_prefix("Q="))
                    })
                    .map_or(1000, weight);
                (weight > 0 && !tag.is_empty()).then_some((weight, at, tag))
            })
            .collect();
        asked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        asked.into_iter().find_map(|(_, _, tag)| self.resolve(tag))
    }
}

/// A q-value in thousandths: `1`, `0.8`, `0.853`. One that is not a
/// q-value counts as `1`, as every tag counted before the registry read them.
fn weight(value: &str) -> u16 {
    let value = value.trim();
    let (whole, part) = value.split_once('.').unwrap_or((value, ""));
    if part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
        return 1000;
    }
    let thousandths = format!("{part:0<3}").parse::<u16>().unwrap_or(0);
    if whole == "0" { thousandths } else { 1000 }
}
