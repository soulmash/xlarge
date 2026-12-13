//! The company's standards watch (spec 161).
//!
//! A pin file names each public source and the last identifier a person
//! accepted. This crate compares those pins with pages saved in the
//! repository. It does not open a socket. A difference opens one review
//! and leaves the pin where it was. A page that yields no identifier
//! opens a review that says the source could not be read, and that review
//! records no change. A second run of the same page opens no second review.
//!
//! Neither server depends on this crate. The recipe is not a workspace job.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// What one comparison found. `opened` is true only when this run created
/// the review. A repeat of the same page leaves the one review in place.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct Report {
    pub id: String,
    pub kind: Kind,
    pub opened: bool,
}

/// `Same` writes nothing. `Change` records the identifier the page showed.
/// `Unread` records no identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Same,
    Change,
    Unread,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Same => "same",
            Self::Change => "change",
            Self::Unread => "unread",
        }
    }
}

#[derive(Debug)]
#[must_use]
pub struct WatchError {
    message: String,
}

impl WatchError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for WatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for WatchError {}

#[derive(Debug, Deserialize)]
struct PinFile {
    #[serde(default)]
    source: Vec<Source>,
}

#[derive(Debug, Deserialize, Clone)]
struct Source {
    id: String,
    name: String,
    address: String,
    shape: String,
    pin: String,
    #[serde(default)]
    feed: String,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct Stored {
    id: String,
    address: String,
    day: String,
    kind: String,
    pin: String,
    #[serde(default)]
    seen: Option<String>,
    note: String,
    #[serde(default)]
    screens: Vec<String>,
    #[serde(default)]
    specs: Vec<u16>,
    #[serde(default)]
    approved_by: Option<String>,
    #[serde(default)]
    approved_on: Option<String>,
    #[serde(default)]
    transition_on: Option<String>,
}

enum Reading {
    Seen(String),
    Unread,
}

/// Compare `pins` with the pages in `pages` and write reviews into `reviews`.
/// The pin file is only read. `day` is the day written on a review this run
/// creates (`YYYY-MM-DD`).
pub fn watch(
    pins: &Path,
    pages: &Path,
    reviews: &Path,
    day: &str,
) -> Result<Vec<Report>, WatchError> {
    if !is_day(day) {
        return Err(WatchError::new("a review's day is YYYY-MM-DD"));
    }
    let sources = read_pins(pins)?;
    fs::create_dir_all(reviews).map_err(|error| WatchError::new(format!("reviews: {error}")))?;
    let mut reports = Vec::with_capacity(sources.len());
    for source in &sources {
        let page = pages.join(format!("{}.txt", source.id));
        let reading = match read_page(&page) {
            Ok(body) => identify(&source.shape, &body, &source.pin),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Reading::Unread,
            Err(error) => return Err(WatchError::new(format!("{}: {error}", source.id))),
        };
        if matches!(reading, Reading::Seen(ref seen) if seen == &source.pin) {
            reports.push(Report {
                id: source.id.clone(),
                kind: Kind::Same,
                opened: false,
            });
            continue;
        }
        let (kind, seen, note) = match reading {
            Reading::Seen(seen) => (
                Kind::Change,
                Some(seen),
                "the identifier differs from the pin".to_string(),
            ),
            Reading::Unread => (
                Kind::Unread,
                None,
                "the source could not be read".to_string(),
            ),
        };
        let stored = Stored {
            id: source.id.clone(),
            address: source.address.clone(),
            day: day.to_string(),
            kind: kind.as_str().to_string(),
            pin: source.pin.clone(),
            seen,
            note,
            screens: Vec::new(),
            specs: Vec::new(),
            approved_by: None,
            approved_on: None,
            transition_on: None,
        };
        let path = reviews.join(format!("{}.toml", source.id));
        let opened = write_once(&path, &stored)?;
        reports.push(Report {
            id: source.id.clone(),
            kind,
            opened,
        });
    }
    Ok(reports)
}

fn is_day(day: &str) -> bool {
    let bytes = day.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && day.chars().all(|c| c.is_ascii_digit() || c == '-')
}

fn read_pins(path: &Path) -> Result<Vec<Source>, WatchError> {
    let text =
        fs::read_to_string(path).map_err(|error| WatchError::new(format!("pins: {error}")))?;
    let file: PinFile =
        toml::from_str(&text).map_err(|error| WatchError::new(format!("pins: {error}")))?;
    if file.source.is_empty() {
        return Err(WatchError::new("pins: the file names no source"));
    }
    let mut seen = Vec::new();
    for source in &file.source {
        if !valid_id(&source.id) {
            return Err(WatchError::new(format!(
                "pins: {} is not a source id",
                source.id
            )));
        }
        if seen.contains(&source.id) {
            return Err(WatchError::new(format!(
                "pins: {} is named twice",
                source.id
            )));
        }
        seen.push(source.id.clone());
        if source.address.is_empty() || source.pin.is_empty() || source.name.is_empty() {
            return Err(WatchError::new(format!(
                "pins: {} is missing a name, an address, or a pin",
                source.id
            )));
        }
        if !source.feed.is_empty() && !source.feed.starts_with("https://") {
            return Err(WatchError::new(format!(
                "pins: {} names a feed that is not an https address",
                source.id
            )));
        }
        if !known_shape(&source.shape) {
            return Err(WatchError::new(format!(
                "pins: {} has no reader for {}",
                source.id, source.shape
            )));
        }
    }
    Ok(file.source)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|character| character.is_ascii_lowercase() || character.is_ascii_digit())
        })
}

fn known_shape(shape: &str) -> bool {
    matches!(
        shape,
        "edition" | "codes" | "built" | "rows" | "file" | "version"
    )
}

fn read_page(path: &Path) -> std::io::Result<String> {
    fs::read_to_string(path)
}

fn identify(shape: &str, body: &str, pin: &str) -> Reading {
    match shape {
        "edition" => one(body, "edition")
            .and_then(|edition| {
                one(body, "stage")
                    .map(|stage| Reading::Seen(format!("edition {edition}, stage {stage}")))
            })
            .unwrap_or(Reading::Unread),
        "codes" => joined(&many(body, "code"))
            .map(Reading::Seen)
            .unwrap_or(Reading::Unread),
        "built" => {
            let items = many(body, "items");
            if items.len() == 1 && items[0] == "0" {
                Reading::Seen(pin.to_string())
            } else if items.len() == 1 {
                match one(body, "built") {
                    Some(day) => {
                        let mut parts = vec![day];
                        parts.extend(many(body, "item"));
                        Reading::Seen(parts.join(", "))
                    }
                    None => Reading::Unread,
                }
            } else {
                Reading::Unread
            }
        }
        "rows" => joined(&many(body, "row"))
            .map(Reading::Seen)
            .unwrap_or(Reading::Unread),
        "file" => one(body, "file")
            .map(Reading::Seen)
            .unwrap_or(Reading::Unread),
        "version" => joined(&many(body, "version"))
            .map(Reading::Seen)
            .unwrap_or(Reading::Unread),
        _ => Reading::Unread,
    }
}

fn one(body: &str, key: &str) -> Option<String> {
    let found = many(body, key);
    if found.len() == 1 {
        found.into_iter().next()
    } else {
        None
    }
}

fn many(body: &str, key: &str) -> Vec<String> {
    let prefix = format!("{key}:");
    body.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            line.strip_prefix(&prefix)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        .collect()
}

fn joined(values: &[String]) -> Option<String> {
    if values.is_empty() {
        return None;
    }
    let mut values = values.to_vec();
    values.sort();
    Some(values.join(", "))
}

/// Write the review when the directory does not already hold this one.
/// Returns whether a file was created.
fn write_once(path: &Path, review: &Stored) -> Result<bool, WatchError> {
    if path.is_file() {
        let text = fs::read_to_string(path)
            .map_err(|error| WatchError::new(format!("review: {error}")))?;
        let existing: Stored =
            toml::from_str(&text).map_err(|error| WatchError::new(format!("review: {error}")))?;
        if existing.id == review.id
            && existing.kind == review.kind
            && existing.pin == review.pin
            && existing.seen == review.seen
            && existing.note == review.note
            && existing.address == review.address
        {
            return Ok(false);
        }
        fs::write(path, render(review))
            .map_err(|error| WatchError::new(format!("review: {error}")))?;
        return Ok(false);
    }
    fs::write(path, render(review)).map_err(|error| WatchError::new(format!("review: {error}")))?;
    Ok(true)
}

fn render(review: &Stored) -> String {
    let mut text = String::new();
    line(&mut text, "id", &review.id);
    line(&mut text, "address", &review.address);
    line(&mut text, "day", &review.day);
    line(&mut text, "kind", &review.kind);
    line(&mut text, "pin", &review.pin);
    if let Some(seen) = &review.seen {
        line(&mut text, "seen", seen);
    }
    line(&mut text, "note", &review.note);
    if !review.screens.is_empty() {
        text.push_str("screens = [");
        for (index, screen) in review.screens.iter().enumerate() {
            if index > 0 {
                text.push_str(", ");
            }
            text.push('"');
            text.push_str(screen);
            text.push('"');
        }
        text.push_str("]\n");
    }
    if !review.specs.is_empty() {
        text.push_str("specs = [");
        for (index, spec) in review.specs.iter().enumerate() {
            if index > 0 {
                text.push_str(", ");
            }
            text.push_str(&spec.to_string());
        }
        text.push_str("]\n");
    }
    if let Some(person) = &review.approved_by {
        line(&mut text, "approved_by", person);
    }
    if let Some(day) = &review.approved_on {
        line(&mut text, "approved_on", day);
    }
    if let Some(day) = &review.transition_on {
        line(&mut text, "transition_on", day);
    }
    text
}

/// The pack this release carries. An open review is not in it.
pub const PACK: &str = include_str!("../../../docs/standards/pack.toml");

const FORBIDDEN: &[&str] = &["abstract", "preview", "price", "shall", "this standard"];

/// Record a transition day a person typed. An empty day is not invented.
pub fn transition(review: &Path, day: &str) -> Result<(), WatchError> {
    if !is_day(day) {
        return Err(WatchError::new("a transition day is YYYY-MM-DD"));
    }
    let mut stored = read_review(review)?;
    if stored.approved_by.is_none() {
        return Err(WatchError::new("a transition day follows an approval"));
    }
    stored.transition_on = Some(day.to_string());
    fs::write(review, render(&stored))
        .map_err(|error| WatchError::new(format!("review: {error}")))?;
    Ok(())
}

/// The next pack: approved reviews only, one version, no standard text.
pub fn publish(reviews: &Path, version: u32) -> Result<String, WatchError> {
    if version == 0 {
        return Err(WatchError::new("a pack version starts at 1"));
    }
    let mut files = review_files(reviews)?;
    files.sort();
    let mut changes = Vec::new();
    for path in files {
        let stored = read_review(&path)?;
        if stored.approved_by.is_none() {
            continue;
        }
        let Some(seen) = stored.seen.clone() else {
            continue;
        };
        changes.push((path, stored, seen));
    }
    let mut text = format!("version = {version}\n");
    for (_, stored, seen) in &changes {
        text.push_str("\n[[change]]\n");
        line(&mut text, "id", &stored.id);
        line(&mut text, "identifier", seen);
        line(&mut text, "address", &stored.address);
        if !stored.screens.is_empty() {
            text.push_str("screens = [");
            for (index, screen) in stored.screens.iter().enumerate() {
                if index > 0 {
                    text.push_str(", ");
                }
                text.push('"');
                text.push_str(screen);
                text.push('"');
            }
            text.push_str("]\n");
        }
        if !stored.specs.is_empty() {
            text.push_str("specs = [");
            for (index, spec) in stored.specs.iter().enumerate() {
                if index > 0 {
                    text.push_str(", ");
                }
                text.push_str(&spec.to_string());
            }
            text.push_str("]\n");
        }
        if let Some(person) = &stored.approved_by {
            line(&mut text, "approved_by", person);
        }
        if let Some(day) = &stored.approved_on {
            line(&mut text, "approved_on", day);
        }
        if let Some(day) = &stored.transition_on {
            line(&mut text, "transition_on", day);
        }
    }
    let lower = text.to_lowercase();
    for word in FORBIDDEN {
        if lower.contains(word) {
            return Err(WatchError::new(format!("a pack holds no {word}")));
        }
    }
    Ok(text)
}

/// What the scripted model is shown. A customer's row is not a field here.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct Shown {
    pub source: String,
    pub address: String,
    pub pin: String,
    pub seen: String,
}

/// The screens and the spec numbers a person has to read. No standard text.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub struct Impact {
    pub screens: Vec<String>,
    pub specs: Vec<u16>,
}

const SCREENS: &[&str] = &[
    "accreditation.list",
    "qc.validations",
    "lab_reports.report",
    "standards.transitions",
];

const SPECS: &[u16] = &[20, 33, 36, 97, 150, 157, 158, 159, 160];

/// The company's script. It reads the difference and names our screens and
/// our specs. It is not a call to a provider.
pub fn company_script(shown: &Shown) -> Impact {
    let (screens, specs): (&[&str], &[u16]) = match shown.source.as_str() {
        "iso-iec-17025" | "iso-15189" => (&["accreditation.list", "standards.transitions"], &[97]),
        "iso-iec-17020" => (&["accreditation.list", "standards.transitions"], &[158]),
        "ilac-publications" => (&["qc.validations", "standards.transitions"], &[97]),
        "ilac-feed" => (&["standards.transitions"], &[97]),
        "turkak-announcements" => (&["standards.transitions"], &[158]),
        "turkak-documents" => (&["standards.transitions"], &[97]),
        "tbds-web" | "tbds-manual" => (&["standards.transitions"], &[157]),
        "gib-guides" => (&["standards.transitions"], &[20, 160]),
        "btk-eshs" => (&["standards.transitions"], &[159]),
        _ => (&["standards.transitions"], &[97]),
    };
    Impact {
        screens: screens.iter().map(|screen| (*screen).to_string()).collect(),
        specs: specs.to_vec(),
    }
}

/// Draft the impact onto one open review. The script sees [`Shown`] and
/// nothing else. The pin stays where it was.
pub fn draft(path: &Path, script: impl FnOnce(&Shown) -> Impact) -> Result<Impact, WatchError> {
    let mut stored = read_review(path)?;
    let Some(seen) = stored.seen.clone() else {
        return Err(WatchError::new("an unread source is not a change"));
    };
    let shown = Shown {
        source: stored.id.clone(),
        address: stored.address.clone(),
        pin: stored.pin.clone(),
        seen,
    };
    let impact = script(&shown);
    check_impact(&impact)?;
    stored.screens = impact.screens.clone();
    stored.specs = impact.specs.clone();
    fs::write(path, render(&stored))
        .map_err(|error| WatchError::new(format!("review: {error}")))?;
    Ok(impact)
}

fn check_impact(impact: &Impact) -> Result<(), WatchError> {
    if impact.screens.is_empty() || impact.specs.is_empty() {
        return Err(WatchError::new("an impact names a screen and a spec"));
    }
    for screen in &impact.screens {
        if !SCREENS.contains(&screen.as_str()) {
            return Err(WatchError::new(format!(
                "an impact names {screen}, which is not our screen"
            )));
        }
    }
    for spec in &impact.specs {
        if !SPECS.contains(spec) {
            return Err(WatchError::new(format!(
                "an impact names spec {spec}, which is not ours"
            )));
        }
    }
    Ok(())
}

/// Record the person's name and the day, and move that source's pin to the
/// identifier the review showed. An unread review cannot be approved.
pub fn approve(pins: &Path, review: &Path, person: &str, day: &str) -> Result<(), WatchError> {
    if person.is_empty() || person.chars().any(char::is_control) {
        return Err(WatchError::new("an approval names the person"));
    }
    if !is_day(day) {
        return Err(WatchError::new("a review's day is YYYY-MM-DD"));
    }
    let mut stored = read_review(review)?;
    let Some(seen) = stored.seen.clone() else {
        return Err(WatchError::new("an unread source is not a change"));
    };
    if stored.kind != "change" {
        return Err(WatchError::new("an unread source is not a change"));
    }
    if stored.screens.is_empty() {
        return Err(WatchError::new("an approval follows a drafted impact"));
    }
    if stored.approved_by.is_some() {
        return Ok(());
    }
    let text =
        fs::read_to_string(pins).map_err(|error| WatchError::new(format!("pins: {error}")))?;
    let updated = set_pin(&text, &stored.id, &seen)?;
    stored.approved_by = Some(person.to_string());
    stored.approved_on = Some(day.to_string());
    fs::write(review, render(&stored))
        .map_err(|error| WatchError::new(format!("review: {error}")))?;
    fs::write(pins, updated).map_err(|error| WatchError::new(format!("pins: {error}")))?;
    Ok(())
}

fn read_review(path: &Path) -> Result<Stored, WatchError> {
    let text =
        fs::read_to_string(path).map_err(|error| WatchError::new(format!("review: {error}")))?;
    toml::from_str(&text).map_err(|error| WatchError::new(format!("review: {error}")))
}

fn set_pin(text: &str, id: &str, pin: &str) -> Result<String, WatchError> {
    let marker = format!("id = \"{id}\"");
    let mut out = String::new();
    let mut in_source = false;
    let mut replaced = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("[[") {
            in_source = false;
        }
        if trimmed == marker {
            in_source = true;
        }
        if in_source && trimmed.starts_with("pin = ") && !replaced {
            out.push_str("pin = \"");
            for character in pin.chars() {
                if character == '\\' || character == '"' {
                    out.push('\\');
                }
                out.push(character);
            }
            out.push_str("\"\n");
            replaced = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    if !replaced {
        return Err(WatchError::new(format!("pins: {id} has no pin")));
    }
    Ok(out)
}

fn line(text: &mut String, key: &str, value: &str) {
    text.push_str(key);
    text.push_str(" = ");
    text.push('"');
    for character in value.chars() {
        if character == '\\' || character == '"' {
            text.push('\\');
        }
        text.push(character);
    }
    text.push('"');
    text.push('\n');
}

/// The reviews directory after a run, for a test that counts files.
pub fn review_files(dir: &Path) -> Result<Vec<PathBuf>, WatchError> {
    let mut files = Vec::new();
    let entries =
        fs::read_dir(dir).map_err(|error| WatchError::new(format!("reviews: {error}")))?;
    for entry in entries {
        let entry = entry.map_err(|error| WatchError::new(format!("reviews: {error}")))?;
        if entry.path().extension().and_then(|ext| ext.to_str()) == Some("toml") {
            files.push(entry.path());
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn scratch(name: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "xlarge-standards-{}-{name}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn pins(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("pins.toml");
        fs::write(&path, body).unwrap();
        path
    }

    fn repo() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn a_different_edition_opens_one_review_and_the_second_run_opens_none() {
        let dir = scratch("edition");
        let pin_file = pins(
            &dir,
            r#"
[[source]]
id = "iso-iec-17025"
name = "ISO/IEC 17025"
address = "https://www.iso.org/standard/66912.html"
shape = "edition"
pin = "edition 3, stage 90.93"
"#,
        );
        let pages = dir.join("pages");
        fs::create_dir(&pages).unwrap();
        fs::write(
            pages.join("iso-iec-17025.txt"),
            "title: ISO/IEC 17025\nedition: 4\nstage: 60.60\n",
        )
        .unwrap();
        let reviews = dir.join("reviews");
        let before = fs::read(&pin_file).unwrap();
        let first = watch(&pin_file, &pages, &reviews, "2026-10-29").unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].kind, Kind::Change);
        assert!(first[0].opened);
        let text = fs::read_to_string(reviews.join("iso-iec-17025.toml")).unwrap();
        assert!(text.contains("seen = \"edition 4, stage 60.60\""));
        assert!(text.contains("https://www.iso.org/standard/66912.html"));
        assert!(text.contains("day = \"2026-10-29\""));
        assert_eq!(fs::read(&pin_file).unwrap(), before);

        let second = watch(&pin_file, &pages, &reviews, "2026-10-30").unwrap();
        assert_eq!(second[0].kind, Kind::Change);
        assert!(!second[0].opened);
        assert_eq!(review_files(&reviews).unwrap().len(), 1);
        let again = fs::read_to_string(reviews.join("iso-iec-17025.toml")).unwrap();
        assert!(again.contains("day = \"2026-10-29\""));
        assert_eq!(fs::read(&pin_file).unwrap(), before);
    }

    #[test]
    fn a_title_with_no_rows_records_no_change() {
        let dir = scratch("title");
        let pin_file = pins(
            &dir,
            r#"
[[source]]
id = "turkak-documents"
name = "TURKAK documents"
address = "https://asist.turkak.org.tr/tr/QMS/QMSDocumentsList"
shape = "rows"
pin = "P701 20 2024-06-11"
"#,
        );
        let pages = dir.join("pages");
        fs::create_dir(&pages).unwrap();
        fs::write(pages.join("turkak-documents.txt"), "title: QMS Documents\n").unwrap();
        let reviews = dir.join("reviews");
        let before = fs::read(&pin_file).unwrap();
        let found = watch(&pin_file, &pages, &reviews, "2026-10-29").unwrap();
        assert_eq!(found[0].kind, Kind::Unread);
        assert!(found[0].opened);
        let text = fs::read_to_string(reviews.join("turkak-documents.toml")).unwrap();
        assert!(text.contains("the source could not be read"));
        assert!(!text.contains("seen"));
        assert!(text.contains("kind = \"unread\""));
        assert_eq!(fs::read(&pin_file).unwrap(), before);
        let second = watch(&pin_file, &pages, &reviews, "2026-10-29").unwrap();
        assert!(!second[0].opened);
        assert_eq!(review_files(&reviews).unwrap().len(), 1);
    }

    #[test]
    fn an_empty_feed_is_not_a_change_and_a_missing_page_is_unread() {
        let dir = scratch("feed");
        let pin_file = pins(
            &dir,
            r#"
[[source]]
id = "ilac-feed"
name = "ILAC feed"
address = "https://ilac.org/feed/"
shape = "built"
pin = "2026-03-02"

[[source]]
id = "iso-iec-17020"
name = "ISO/IEC 17020"
address = "https://www.iso.org/standard/86292.html"
shape = "edition"
pin = "edition 3, stage 60.60"
"#,
        );
        let pages = dir.join("pages");
        fs::create_dir(&pages).unwrap();
        fs::write(
            pages.join("ilac-feed.txt"),
            "title: ILAC\nbuilt: 2026-11-01\nitems: 0\n",
        )
        .unwrap();
        let reviews = dir.join("reviews");
        let found = watch(&pin_file, &pages, &reviews, "2026-10-29").unwrap();
        assert_eq!(found[0].kind, Kind::Same);
        assert_eq!(found[1].kind, Kind::Unread);
        assert!(found[1].opened);
        let unread = fs::read_to_string(reviews.join("iso-iec-17020.toml")).unwrap();
        assert!(!unread.contains("seen"));
        assert!(!reviews.join("ilac-feed.toml").exists());
    }

    #[test]
    fn the_saved_pages_match_the_pins_and_move_none() {
        let root = repo();
        let pin_file = root.join("docs/standards.toml");
        let before = fs::read(&pin_file).unwrap();
        let reviews = scratch("saved");
        let found = watch(
            &pin_file,
            &root.join("docs/standards/pages"),
            &reviews,
            "2026-10-29",
        )
        .unwrap();
        assert!(
            found.iter().all(|report| report.kind == Kind::Same),
            "{found:?}"
        );
        assert!(review_files(&reviews).unwrap().is_empty());
        assert_eq!(fs::read(&pin_file).unwrap(), before);
    }

    #[test]
    fn approving_records_the_person_and_the_script_sees_no_customer_row() {
        let dir = scratch("approve");
        let pin_file = pins(
            &dir,
            r#"
[[source]]
id = "iso-iec-17025"
name = "ISO/IEC 17025"
address = "https://www.iso.org/standard/66912.html"
shape = "edition"
pin = "edition 3, stage 90.93"

[[source]]
id = "turkak-documents"
name = "TURKAK documents"
address = "https://asist.turkak.org.tr/tr/QMS/QMSDocumentsList"
shape = "rows"
pin = "P701 20 2024-06-11"
"#,
        );
        let pages = dir.join("pages");
        fs::create_dir(&pages).unwrap();
        fs::write(
            pages.join("iso-iec-17025.txt"),
            "title: ISO/IEC 17025\nedition: 4\nstage: 60.60\n",
        )
        .unwrap();
        fs::write(pages.join("turkak-documents.txt"), "title: QMS Documents\n").unwrap();
        let reviews = dir.join("reviews");
        watch(&pin_file, &pages, &reviews, "2026-10-29").unwrap();
        let change = reviews.join("iso-iec-17025.toml");
        let unread = reviews.join("turkak-documents.toml");
        let before = fs::read(&pin_file).unwrap();
        assert!(draft(&unread, company_script).is_err());
        assert_eq!(fs::read(&pin_file).unwrap(), before);

        let mut shown_to_script = None;
        let impact = draft(&change, |shown| {
            shown_to_script = Some(shown.clone());
            company_script(shown)
        })
        .unwrap();
        let shown = shown_to_script.unwrap();
        assert_eq!(shown.source, "iso-iec-17025");
        assert_eq!(shown.seen, "edition 4, stage 60.60");
        assert!(!format!("{shown:?}").contains("customer"));
        assert!(impact.screens.contains(&"accreditation.list".to_string()));
        assert!(
            impact
                .screens
                .contains(&"standards.transitions".to_string())
        );
        assert_eq!(impact.specs, vec![97]);
        let drafted = fs::read_to_string(&change).unwrap();
        assert!(!drafted.contains("approved_by"));
        assert!(!drafted.contains("shall"));
        assert!(!drafted.contains("abstract"));
        assert_eq!(fs::read(&pin_file).unwrap(), before);

        approve(&pin_file, &change, "Ada", "2026-10-29").unwrap();
        let approved = fs::read_to_string(&change).unwrap();
        assert!(approved.contains("approved_by = \"Ada\""));
        assert!(approved.contains("approved_on = \"2026-10-29\""));
        let pins_after = fs::read_to_string(&pin_file).unwrap();
        assert!(pins_after.contains("pin = \"edition 4, stage 60.60\""));
        assert!(pins_after.contains("pin = \"P701 20 2024-06-11\""));
        assert!(approve(&pin_file, &unread, "Ada", "2026-10-29").is_err());
        let again = watch(&pin_file, &pages, &reviews, "2026-10-30").unwrap();
        assert_eq!(review_files(&reviews).unwrap().len(), 2);
        assert!(again.iter().all(|report| !report.opened));
    }

    #[test]
    fn the_pack_holds_an_approved_change_and_no_copyrighted_body() {
        let root = repo();
        let packed = fs::read_to_string(root.join("docs/standards/pack.toml")).unwrap();
        assert_eq!(PACK, packed);
        assert!(PACK.contains("version = 1"));
        let lower = PACK.to_lowercase();
        for word in ["abstract", "preview", "price", "shall"] {
            assert!(!lower.contains(word), "{word}");
        }

        let dir = scratch("pack");
        let pin_file = pins(
            &dir,
            r#"
[[source]]
id = "iso-iec-17025"
name = "ISO/IEC 17025"
address = "https://www.iso.org/standard/66912.html"
shape = "edition"
pin = "edition 3, stage 90.93"

[[source]]
id = "iso-iec-17020"
name = "ISO/IEC 17020"
address = "https://www.iso.org/standard/86292.html"
shape = "edition"
pin = "edition 3, stage 60.60"
"#,
        );
        let pages = dir.join("pages");
        fs::create_dir(&pages).unwrap();
        fs::write(
            pages.join("iso-iec-17025.txt"),
            "edition: 4\nstage: 60.60\n",
        )
        .unwrap();
        fs::write(
            pages.join("iso-iec-17020.txt"),
            "edition: 4\nstage: 60.60\n",
        )
        .unwrap();
        let reviews = dir.join("reviews");
        watch(&pin_file, &pages, &reviews, "2026-10-29").unwrap();
        let first = reviews.join("iso-iec-17025.toml");
        let second = reviews.join("iso-iec-17020.toml");
        let _ = draft(&first, company_script).unwrap();
        approve(&pin_file, &first, "Ada", "2026-10-29").unwrap();
        let pack = publish(&reviews, 1).unwrap();
        assert!(pack.contains("version = 1"));
        assert!(pack.contains("iso-iec-17025"));
        assert!(!pack.contains("iso-iec-17020"));
        assert!(!pack.contains("transition_on"));
        assert!(!pack.to_lowercase().contains("abstract"));
        assert!(!pack.to_lowercase().contains("price"));
        transition(&first, "2027-03-27").unwrap();
        let next = publish(&reviews, 2).unwrap();
        assert!(next.contains("version = 2"));
        assert!(next.contains("transition_on = \"2027-03-27\""));
        let _ = draft(&second, company_script).unwrap();
        let mut stolen = fs::read_to_string(&second).unwrap();
        stolen.push_str("note = \"the price of the abstract\"\n");
        stolen.push_str("approved_by = \"Ada\"\n");
        stolen.push_str("approved_on = \"2026-10-29\"\n");
        fs::write(&second, stolen).unwrap();
        assert!(publish(&reviews, 2).is_err());
    }

    #[test]
    fn the_watch_is_not_a_workspace_job_and_neither_build_names_it() {
        let root = repo();
        let background =
            fs::read_to_string(root.join("src/apps/server/src/background.rs")).unwrap();
        assert!(
            !background.contains("standards"),
            "the watch is not a workspace job"
        );
        let edition = "enterprise";
        let paths = [
            "src/apps/server/Cargo.toml".to_string(),
            format!("src/{edition}/Cargo.toml"),
            format!("src/{edition}/apps/xlarge-{edition}/Cargo.toml"),
        ];
        for path in paths {
            // The enterprise checkout is private: a clean copy of the public
            // tree (the image's build) has only the server's file.
            if path.contains(edition) && !root.join(&path).exists() {
                continue;
            }
            let text = fs::read_to_string(root.join(&path)).unwrap();
            assert!(
                !text.contains("xlarge-standards"),
                "{path} must not build the watch"
            );
        }
        let recipe = fs::read_to_string(root.join("stack.just")).unwrap();
        let start = recipe.find("\nstandards:").expect("just standards");
        let body = &recipe[start..recipe.len().min(start + 400)];
        assert!(body.contains("xlarge-standards"));
        assert!(body.contains("--pages"));
        assert!(!body.contains("curl"));
        assert!(!body.contains("job.at_hour"));
        let manifest = fs::read_to_string(root.join("src/standards/Cargo.toml")).unwrap();
        assert!(!manifest.contains("reqwest"));
        assert!(!manifest.contains("ureq"));
        assert!(!manifest.contains("hyper"));
        assert!(!manifest.contains("tokio"));
        let hosts = [
            "www.iso.org",
            "ilac.org",
            "turkak.org",
            "ebelge.gib.gov.tr",
            "btk.gov.tr",
        ];
        for dir in [
            "src/apps",
            "src/modules",
            "src/platform",
            "src/door",
            "src/harbor",
            "src/verticals",
            "src/enterprise",
        ] {
            for host in hosts {
                let hit = walk_for(&root.join(dir), host);
                assert!(
                    hit.is_none(),
                    "a server tree names {host}: {}",
                    hit.unwrap_or_default()
                );
            }
        }
    }

    fn walk_for(dir: &Path, needle: &str) -> Option<String> {
        let entries = fs::read_dir(dir).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("");
                if name == "target" || name == "node_modules" || name == "dist" {
                    continue;
                }
                if let Some(hit) = walk_for(&path, needle) {
                    return Some(hit);
                }
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !(name.ends_with(".rs")
                || name.ends_with(".toml")
                || name.ends_with(".ts")
                || name.ends_with(".tsx"))
            {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if text.contains(needle) {
                return Some(path.display().to_string());
            }
        }
        None
    }
}
