//! The public scan (spec 209): every tracked line that names a private place.
//!
//! The community core is published as a fresh first commit. Before that day,
//! nothing in the tree may point at the private vault, the read-only
//! references folder, the company's machines or image registry, an account,
//! a real person or a street address, carry a trace of the agent backbone, or
//! name an internal audit or review by its letter or a private decision by
//! its id.
//! This module finds those lines; `just public-scan` runs it over a commit and
//! fails while one is outside the allow list (`docs/public-scan-allow.toml`,
//! each entry with its reason).
//!
//! The patterns are plain text with word edges, not regular expressions, so
//! the crate takes no new dependency beyond SHA-256 and every rule reads in
//! one place. Names and addresses no pattern can guess (a real surname, a
//! street) are given as private terms from a file that is never tracked, so
//! the scan can look for them without publishing them. That file is required:
//! a scan with no terms would say clean about nothing.
//!
//! A binary is read by its content, not only its path. Its type and size are
//! reported and its printable runs are searched like lines, so a name typed
//! into a PDF's text layer or a PNG's `tEXt` chunk is a hit.
//!
//! A folder-wide allow entry (`path = "src/"` or `"*"`) carries the SHA-256
//! of the exact hits it was reviewed against. A line added later changes that
//! digest and the entry stops covering anything until somebody looks again
//! and writes the new digest: the entry never covers a future line.
//!
//! A folder that is not published with the rest may hold an allow list of its
//! own, a file named `public-scan-allow.toml` in it. That list alone judges
//! the folder: its entries name paths inside it and nothing else, and the main
//! list's entries cover no line there. The tree with the folder and the tree
//! without it then ask the main list the same question, and the main list never
//! has to name a path that is not there.

use std::collections::BTreeMap;
use std::fmt;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// What a hit names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The private vault folder, `brain/`.
    Vault,
    /// The read-only folder of other people's repositories.
    References,
    /// The company's SSH host names and its image registry.
    Host,
    /// A cloud account: an AWS-style access key or an `arn:`.
    Account,
    /// A real person: a full name, a macOS home folder, a private term.
    Person,
    /// A street address.
    Address,
    /// A trace of the agent backbone and its tool folders.
    Backbone,
    /// An internal audit or review id, or a private decision id: the
    /// company's own letters for a finding, which belong in its notes.
    AuditId,
}

impl Kind {
    /// Every kind, in report order.
    pub const ALL: [Kind; 8] = [
        Kind::Vault,
        Kind::References,
        Kind::Host,
        Kind::Account,
        Kind::Person,
        Kind::Address,
        Kind::Backbone,
        Kind::AuditId,
    ];

    /// The name the allow list and the report use.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Vault => "vault",
            Kind::References => "references",
            Kind::Host => "host",
            Kind::Account => "account",
            Kind::Person => "person",
            Kind::Address => "address",
            Kind::Backbone => "backbone",
            Kind::AuditId => "audit-id",
        }
    }

    /// The kind a name stands for.
    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One term the scan looks for that is not in its source: a surname, a street.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    pub kind: Kind,
    pub text: String,
}

/// Reads the private terms: one `<kind> <term>` per line, `#` starts a
/// comment. The term is matched as a whole word, case-insensitively.
pub fn parse_terms(text: &str) -> Result<Vec<Term>, String> {
    let mut terms = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (kind, term) = line
            .split_once(char::is_whitespace)
            .ok_or_else(|| format!("line {}: want \"<kind> <term>\"", index + 1))?;
        let kind = Kind::from_name(kind)
            .ok_or_else(|| format!("line {}: no kind named {kind:?}", index + 1))?;
        let term = term.trim();
        if term.is_empty() {
            return Err(format!("line {}: the term is empty", index + 1));
        }
        terms.push(Term {
            kind,
            text: term.to_string(),
        });
    }
    Ok(terms)
}

/// One line that names a private place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub kind: Kind,
    pub path: String,
    /// 1-based; 0 when the file's path itself is the hit, or when the hit is
    /// an embedded string in a binary.
    pub line: usize,
    pub text: String,
}

fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `needle` as a whole word in any case: no word character on either side.
fn has_word_folded(hay: &str, needle: &str) -> bool {
    let (hay, needle) = (hay.to_lowercase(), needle.to_lowercase());
    starts(&hay, &needle, &[]).into_iter().any(|at| {
        hay[at + needle.len()..]
            .chars()
            .next()
            .is_none_or(|c| !word_char(c))
    })
}

/// Every byte offset where `needle` starts in `hay` with no word character
/// (nor any of `also`) right before it.
fn starts(hay: &str, needle: &str, also: &[char]) -> Vec<usize> {
    hay.match_indices(needle)
        .map(|(at, _)| at)
        .filter(|&at| {
            hay[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !word_char(c) && !also.contains(&c))
        })
        .collect()
}

/// The company's SSH host names and its image registry.
const HOSTS: [&str; 3] = ["yerly-box", "yerly-tunnel", "ghcr.io/yerlytech"];

/// The agent backbone and the folders of the tools it writes for.
const BACKBONE: [&str; 4] = [".ai-backbone", ".agents", ".claude", ".junie"];

// turkish-on-purpose: Turkish street words are what an address in this
// country is written with; the scan has to name them to find one.
const STREET_WORDS: [&str; 10] = [
    "Mahallesi",
    "Mah.",
    "Caddesi",
    "Cad.",
    "Sokak",
    "Sokağı",
    "Sok.",
    "Bulvarı",
    "Blv.",
    "Apt.",
];

// turkish-on-purpose: common Turkish first names; one followed by a capitalised
// word reads as a real person's full name, and test data written that way has
// to be allowed by name, with its reason.
const FIRST_NAMES: [&str; 30] = [
    "Ahmet", "Mehmet", "Mustafa", "Ali", "Hasan", "Hüseyin", "İbrahim", "Murat", "Emre", "Can",
    "Ayşe", "Fatma", "Emine", "Hatice", "Zeynep", "Elif", "Merve", "Selin", "Deniz", "Ece",
    "Burak", "Kemal", "Cem", "Ozan", "Oğuz", "Ömer", "Yusuf", "Leyla", "Sevgi", "Derya",
];

// turkish-on-purpose: the forms of address that follow a first name; "Ahmet
// Bey" is how a letter greets somebody, not a full name.
const HONORIFICS: [&str; 4] = ["Bey", "Hanım", "Hoca", "Usta"];

fn has_full_name(line: &str) -> bool {
    FIRST_NAMES.iter().any(|first| {
        starts(line, first, &[]).into_iter().any(|at| {
            let rest = &line[at + first.len()..];
            let Some(surname) = rest.strip_prefix(' ') else {
                return false;
            };
            let word: String = surname.chars().take_while(|c| word_char(*c)).collect();
            let mut chars = word.chars();
            chars.next().is_some_and(char::is_uppercase)
                && chars.clone().count() >= 2
                && chars.all(char::is_lowercase)
                && !HONORIFICS.contains(&word.as_str())
        })
    })
}

/// A street word with a capitalised name right before it: `Gul Sokak`, not
/// the form label `Sokak` alone.
fn has_street(line: &str) -> bool {
    STREET_WORDS.iter().any(|street| {
        starts(line, street, &[]).into_iter().any(|at| {
            let right = line[at + street.len()..]
                .chars()
                .next()
                .is_none_or(|c| !word_char(c));
            let Some(before) = line[..at].strip_suffix(' ') else {
                return false;
            };
            let name: String = before
                .chars()
                .rev()
                .take_while(|c| word_char(*c))
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            (street.ends_with('.') || right) && name.chars().next().is_some_and(char::is_uppercase)
        })
    })
}

/// A macOS home folder with a real account name after it. `/Users/{}` and
/// `/Users/Shared` are not a person.
fn has_home_folder(line: &str) -> bool {
    starts(line, "/Users/", &[]).into_iter().any(|at| {
        let name: String = line[at + "/Users/".len()..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            .collect();
        name.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
            && name != "Shared"
    })
}

/// An AWS-style access key id: AKIA or ASIA and sixteen capitals or digits.
fn has_access_key(line: &str) -> bool {
    ["AKIA", "ASIA"].iter().any(|prefix| {
        starts(line, prefix, &[]).into_iter().any(|at| {
            let tail = &line[at + prefix.len()..];
            tail.len() >= 16
                && tail[..16]
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                && tail[16..].chars().next().is_none_or(|c| !word_char(c))
        })
    })
}

/// An Amazon resource name, `arn:<partition>:`.
fn has_arn(line: &str) -> bool {
    starts(line, "arn:", &[]).into_iter().any(|at| {
        let tail = &line[at + "arn:".len()..];
        let partition: String = tail
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || *c == '-')
            .collect();
        !partition.is_empty() && tail[partition.len()..].starts_with(':')
    })
}

/// Short capital words that follow a column or word named audit in a query or
/// a sentence (`audit ON audit_answer`, `audit IS NONE`) and are no letter.
const NOT_LETTER_IDS: [&str; 26] = [
    "A", "I", "ON", "IN", "IS", "OR", "AS", "TO", "BY", "OF", "AT", "IF", "NO", "OK", "ID", "UP",
    "DO", "GO", "SO", "AN", "BE", "IT", "ME", "MY", "WE", "US",
];

/// A capital letter or two and at most one digit, as a whole word: the
/// letter an internal audit or review is filed under (`Z2`, a pair of
/// capitals). Returns its length in bytes.
fn letter_id(rest: &str) -> Option<usize> {
    let caps = rest.chars().take_while(char::is_ascii_uppercase).count();
    if !(1..=2).contains(&caps) {
        return None;
    }
    let digits = rest[caps..]
        .chars()
        .take_while(char::is_ascii_digit)
        .count();
    let end = caps + digits.min(1);
    if digits > 1 || (digits == 0 && NOT_LETTER_IDS.contains(&&rest[..caps])) {
        return None;
    }
    rest[end..]
        .chars()
        .next()
        .is_none_or(|c| !word_char(c))
        .then_some(end)
}

/// Digits right after `at` in `line`, then no word character.
fn digits_then_edge(rest: &str, lower_suffix: bool) -> bool {
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return false;
    }
    let mut tail = &rest[digits..];
    if lower_suffix {
        let Some(letter) = tail.chars().next().filter(char::is_ascii_lowercase) else {
            return false;
        };
        tail = &tail[letter.len_utf8()..];
    }
    tail.chars().next().is_none_or(|c| !word_char(c))
}

/// An internal audit or review id: the company's own letters for a finding,
/// which say nothing to a reader outside it. Found as the word audit followed
/// by a capital letter or two (with at most one digit), the word review
/// followed by a capital, a dash and a number, such a letter right before
/// `, finding <n>` (a note wrapped onto a second line), and a product or
/// platform decision id (two capitals, P then M or F, a dash and a number). The audit chain,
/// the word audited and keys such as `audit.action.x` are not ids.
fn has_audit_id(line: &str) -> bool {
    let after_word = |word: &str| {
        starts(line, word, &[])
            .into_iter()
            .filter_map(|at| line[at + word.len()..].strip_prefix(' '))
            .collect::<Vec<&str>>()
    };
    let audit = ["audit", "Audit"]
        .iter()
        .flat_map(|word| after_word(word))
        .any(|rest| letter_id(rest).is_some());
    let review = ["review", "Review"]
        .iter()
        .flat_map(|word| after_word(word))
        .any(|rest| {
            let caps = rest.chars().take_while(char::is_ascii_uppercase).count();
            (1..=2).contains(&caps)
                && rest[caps..]
                    .strip_prefix('-')
                    .is_some_and(|tail| digits_then_edge(tail, false))
        });
    let wrapped = line.match_indices(", finding ").any(|(at, needle)| {
        let before = &line[..at];
        let id_start = before
            .char_indices()
            .rev()
            .take_while(|(_, c)| word_char(*c))
            .last()
            .map(|(i, _)| i);
        id_start.is_some_and(|i| letter_id(&line[i..]) == Some(at - i))
            && digits_then_edge(&line[at + needle.len()..], false)
    });
    let decision = ["PM-", "PF-"].iter().any(|id| {
        starts(line, id, &[])
            .into_iter()
            .any(|at| digits_then_edge(&line[at + id.len()..], false))
    });
    audit || review || wrapped || decision
}

/// The kinds one line names, each once, in report order.
pub fn kinds_in(line: &str, terms: &[Term]) -> Vec<Kind> {
    let mut found = Vec::new();
    let mut note = |kind: Kind, yes: bool| {
        if yes && !found.contains(&kind) {
            found.push(kind);
        }
    };
    // `brain/` as a folder, not `xbrain/` nor `.brain/`.
    note(Kind::Vault, !starts(line, "brain/", &['.', '-']).is_empty());
    // `.references` as a folder, not the method call `.references()`.
    note(
        Kind::References,
        starts(line, ".references", &[])
            .into_iter()
            .any(|at| !line[at + ".references".len()..].starts_with('(')),
    );
    note(Kind::Host, HOSTS.iter().any(|host| line.contains(host)));
    note(Kind::Account, has_access_key(line) || has_arn(line));
    note(Kind::Person, has_full_name(line) || has_home_folder(line));
    note(Kind::Address, has_street(line));
    // `.claude` as a folder, not `self.claude` nor `docs.claude.com`.
    note(
        Kind::Backbone,
        BACKBONE.iter().any(|trace| {
            starts(line, trace, &['.']).into_iter().any(|at| {
                line[at + trace.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| !word_char(c) && c != '.' && c != '-')
            })
        }),
    );
    note(Kind::AuditId, has_audit_id(line));
    for term in terms {
        note(term.kind, has_word_folded(line, &term.text));
    }
    found.sort();
    found
}

/// Every hit in one file: its path first (line 0), then its lines.
pub fn scan_file(path: &str, text: &str, terms: &[Term]) -> Vec<Hit> {
    let mut hits: Vec<Hit> = kinds_in(path, terms)
        .into_iter()
        .map(|kind| Hit {
            kind,
            path: path.to_string(),
            line: 0,
            text: path.to_string(),
        })
        .collect();
    for (index, line) in text.lines().enumerate() {
        for kind in kinds_in(line, terms) {
            hits.push(Hit {
                kind,
                path: path.to_string(),
                line: index + 1,
                text: line.trim().to_string(),
            });
        }
    }
    hits
}

/// Whether the bytes are a binary: a text file has no NUL byte.
pub fn is_binary(bytes: &[u8]) -> bool {
    bytes.contains(&0)
}

/// The binary's type, from its first bytes, for the report.
pub fn binary_type(bytes: &[u8]) -> &'static str {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => "PNG image",
        [b'%', b'P', b'D', b'F', ..] => "PDF",
        [b'P', b'K', 3, 4, ..] => "ZIP (or OOXML)",
        [0x7f, b'E', b'L', b'F', ..] => "ELF binary",
        [b'G', b'I', b'F', b'8', ..] => "GIF image",
        [0xff, 0xd8, 0xff, ..] => "JPEG image",
        [0xcf, 0xfa, 0xed, 0xfe, ..] | [0xfe, 0xed, 0xfa, 0xce, ..] => "Mach-O binary",
        [0xca, 0xfe, 0xba, 0xbe, ..] | [0xbe, 0xba, 0xfe, 0xca, ..] => "Mach-O binary",
        _ => "binary",
    }
}

/// The printable runs of at least four bytes in a binary: what a person typed
/// into a PDF, a spreadsheet or a PNG's text chunk. Newlines split runs;
/// spaces and tabs stay inside one, so a full name is still one string.
pub fn embedded_strings(bytes: &[u8]) -> Vec<String> {
    let mut runs: Vec<String> = Vec::new();
    let mut current: Vec<u8> = Vec::new();
    let flush = |current: &mut Vec<u8>, runs: &mut Vec<String>| {
        if current.len() >= 4 {
            runs.push(String::from_utf8_lossy(current).trim().to_string());
        }
        current.clear();
    };
    for &byte in bytes {
        let printable =
            byte == b' ' || byte == b'\t' || (0x20..=0x7e).contains(&byte) || byte >= 0x80;
        if printable {
            current.push(byte);
        } else {
            flush(&mut current, &mut runs);
        }
    }
    flush(&mut current, &mut runs);
    runs.retain(|run| run.chars().count() >= 4);
    runs.sort();
    runs.dedup();
    runs
}

/// Every hit in a binary: its path, then the private strings inside it. The
/// line is 0 because a binary has no lines; the text is the printable run, so
/// an allow entry's `contains` reads the same as for a text line.
pub fn scan_binary(path: &str, bytes: &[u8], terms: &[Term]) -> Vec<Hit> {
    let mut hits: Vec<Hit> = kinds_in(path, terms)
        .into_iter()
        .map(|kind| Hit {
            kind,
            path: path.to_string(),
            line: 0,
            text: path.to_string(),
        })
        .collect();
    for run in embedded_strings(bytes) {
        for kind in kinds_in(&run, terms) {
            hits.push(Hit {
                kind,
                path: path.to_string(),
                line: 0,
                text: run.clone(),
            });
        }
    }
    hits.sort_by(|a, b| {
        (a.kind, a.line, &a.path, &a.text).cmp(&(b.kind, b.line, &b.path, &b.text))
    });
    hits.dedup();
    hits
}

/// Every hit in one tracked file, text or binary. The second value is the
/// binary's type when its content was searched, for the report's line.
pub fn scan_bytes(path: &str, bytes: &[u8], terms: &[Term]) -> (Vec<Hit>, Option<&'static str>) {
    if is_binary(bytes) {
        (scan_binary(path, bytes, terms), Some(binary_type(bytes)))
    } else {
        (
            scan_file(path, &String::from_utf8_lossy(bytes), terms),
            None,
        )
    }
}

/// The file name of an allow list: the main one is in `docs/`, and a folder
/// with one of its own is judged by that one alone.
pub const ALLOW_NAME: &str = "public-scan-allow.toml";

/// One allow-list entry: a kind in a file or a folder, and why it may stay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allow {
    pub kind: Kind,
    /// A tracked path, a folder when it ends in `/`, or `*` for every file.
    pub path: String,
    /// When given, only lines that contain this text.
    pub contains: Option<String>,
    /// The SHA-256 of the exact hits this entry was reviewed against. Required
    /// for a folder-wide entry: a later line changes it and needs a new look.
    pub sha256: Option<String>,
    pub reason: String,
    /// Folders with an allow list of their own: this entry covers nothing
    /// there. Filled by `parse_lists`, never read from the file.
    pub except: Vec<String>,
}

impl Allow {
    /// Whether this entry is folder-wide, and so needs its reviewed digest.
    pub fn is_wide(&self) -> bool {
        self.path == "*" || self.path.ends_with('/')
    }

    /// Whether the kind, path and `contains` name this hit, before the digest.
    pub fn covers(&self, hit: &Hit) -> bool {
        let path = if self.path == "*" {
            true
        } else if self.path.ends_with('/') {
            hit.path.starts_with(&self.path)
        } else {
            hit.path == self.path
        };
        hit.kind == self.kind
            && path
            && !self
                .except
                .iter()
                .any(|folder| hit.path.starts_with(folder))
            && self
                .contains
                .as_ref()
                .is_none_or(|text| hit.text.contains(text.as_str()))
    }
}

/// The SHA-256 of the hits an entry was reviewed against, each as
/// `<kind>\0<path>\0<text>\n`. Line numbers are left out so an unrelated
/// insertion above does not demand a new review; a new matching line does.
pub fn reviewed_digest<'a>(hits: impl IntoIterator<Item = &'a Hit>) -> String {
    let mut hasher = Sha256::new();
    for hit in hits {
        hasher.update(hit.kind.name().as_bytes());
        hasher.update([0]);
        hasher.update(hit.path.as_bytes());
        hasher.update([0]);
        hasher.update(hit.text.as_bytes());
        hasher.update(b"\n");
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AllowFile {
    #[serde(default)]
    allow: Vec<RawAllow>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAllow {
    kind: String,
    path: String,
    contains: Option<String>,
    sha256: Option<String>,
    reason: String,
}

/// Reads `docs/public-scan-allow.toml`. An entry without a reason, with an
/// unknown kind, with an empty path or with a `sha256` that is not 64 hex is
/// refused: an allow list that does not say why is how a leak is waved
/// through. A folder-wide entry may omit its digest while it is being
/// reviewed; the scan then fails and asks for one (see `judge`).
pub fn parse_allow(text: &str) -> Result<Vec<Allow>, String> {
    let file: AllowFile = toml::from_str(text).map_err(|e| e.to_string())?;
    file.allow
        .into_iter()
        .enumerate()
        .map(|(index, raw)| {
            let at = format!("entry {} ({})", index + 1, raw.path);
            let kind = Kind::from_name(&raw.kind)
                .ok_or_else(|| format!("{at}: no kind named {:?}", raw.kind))?;
            if raw.path.trim().is_empty() {
                return Err(format!("{at}: the path is empty"));
            }
            if raw.path == "*" && raw.contains.is_none() {
                return Err(format!(
                    "{at}: `*` wants a `contains`, or it allows the kind everywhere"
                ));
            }
            if raw.reason.trim().len() < 10 {
                return Err(format!("{at}: say why, in a sentence"));
            }
            if raw
                .contains
                .as_deref()
                .is_some_and(|text| text.trim().is_empty())
            {
                return Err(format!("{at}: `contains` is empty; leave it out instead"));
            }
            let sha256 = raw.sha256.map(|sum| sum.trim().to_ascii_lowercase());
            if let Some(sum) = &sha256
                && (sum.len() != 64 || !sum.chars().all(|c| c.is_ascii_hexdigit()))
            {
                return Err(format!("{at}: `sha256` must be 64 hexadecimal characters"));
            }
            Ok(Allow {
                kind,
                path: raw.path,
                contains: raw.contains,
                sha256,
                reason: raw.reason,
                except: Vec::new(),
            })
        })
        .collect()
}

/// The folder an allow list other than the main one judges, ending in `/`;
/// `None` for any other file.
pub fn own_list_folder<'a>(path: &'a str, main: &str) -> Option<&'a str> {
    let folder = path.strip_suffix(ALLOW_NAME)?;
    (path != main && folder.ends_with('/')).then_some(folder)
}

/// The main allow list and the lists of the folders that hold their own, each
/// given as its folder (ending in `/`) and its text, as one list of entries:
/// the main list's first, then each folder's in the order given. An entry of a
/// folder's list that names a path outside the folder is refused, and no entry
/// covers a line of a folder below its own that has a list itself.
pub fn parse_lists(main: &str, own: &[(String, String)]) -> Result<Vec<Allow>, String> {
    let mut all = parse_allow(main)?;
    for entry in &mut all {
        entry.except = own.iter().map(|(folder, _)| folder.clone()).collect();
    }
    for (folder, text) in own {
        let mut entries = parse_allow(text).map_err(|e| format!("the list in {folder}: {e}"))?;
        for entry in &mut entries {
            if !entry.path.starts_with(folder.as_str()) {
                return Err(format!(
                    "the list in {folder}: {} is outside the folder; name it in the main list",
                    entry.path
                ));
            }
            entry.except = own
                .iter()
                .map(|(other, _)| other)
                .filter(|other| *other != folder && other.starts_with(folder.as_str()))
                .cloned()
                .collect();
        }
        all.extend(entries);
    }
    Ok(all)
}

/// A folder-wide entry whose reviewed digest does not name its hits now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    /// The entry's index in the allow list.
    pub index: usize,
    /// What the entry says it reviewed; `None` when it carries no digest yet.
    pub expected: Option<String>,
    /// The digest of the hits the entry would cover now.
    pub actual: String,
}

/// What a scan found, split by the allow list.
#[derive(Debug, Default)]
pub struct Report {
    /// Hits no fresh entry covers: each one fails the scan.
    pub open: Vec<Hit>,
    /// Hits an entry covers, with that entry's index.
    pub allowed: Vec<(Hit, usize)>,
    /// Fresh entries that covered nothing: stale, and worth removing.
    pub unused: Vec<usize>,
    /// Folder-wide entries that need a new look: no digest yet, or their
    /// reviewed lines changed. Each one fails the scan too.
    pub needs_review: Vec<Review>,
}

impl Report {
    /// Open and allowed hits per kind, every kind listed.
    pub fn by_kind(&self) -> BTreeMap<Kind, (usize, usize)> {
        let mut counts: BTreeMap<Kind, (usize, usize)> =
            Kind::ALL.into_iter().map(|kind| (kind, (0, 0))).collect();
        for hit in &self.open {
            counts.entry(hit.kind).or_default().0 += 1;
        }
        for (hit, _) in &self.allowed {
            counts.entry(hit.kind).or_default().1 += 1;
        }
        counts
    }

    /// Whether the scan can say clean.
    pub fn is_clean(&self) -> bool {
        self.open.is_empty() && self.needs_review.is_empty()
    }
}

/// Splits every hit by the allow list; the first fresh entry that covers a hit
/// takes it. A folder-wide entry is fresh only while its reviewed digest
/// still names exactly the hits it would cover now.
pub fn judge(hits: Vec<Hit>, allow: &[Allow]) -> Report {
    let mut report = Report::default();
    let covered: Vec<Vec<&Hit>> = allow
        .iter()
        .map(|entry| hits.iter().filter(|hit| entry.covers(hit)).collect())
        .collect();
    let actual: Vec<String> = covered
        .iter()
        .map(|list| reviewed_digest(list.iter().copied()))
        .collect();
    let mut fresh = vec![true; allow.len()];
    for (index, entry) in allow.iter().enumerate() {
        match &entry.sha256 {
            Some(expected) => {
                if *expected != actual[index] {
                    fresh[index] = false;
                    report.needs_review.push(Review {
                        index,
                        expected: Some(expected.clone()),
                        actual: actual[index].clone(),
                    });
                }
            }
            None if entry.is_wide() => {
                fresh[index] = false;
                report.needs_review.push(Review {
                    index,
                    expected: None,
                    actual: actual[index].clone(),
                });
            }
            None => {}
        }
    }
    let mut used = vec![false; allow.len()];
    for hit in hits {
        let found = allow
            .iter()
            .enumerate()
            .position(|(index, entry)| fresh[index] && entry.covers(&hit));
        match found {
            Some(index) => {
                used[index] = true;
                report.allowed.push((hit, index));
            }
            None => report.open.push(hit),
        }
    }
    report.unused = used
        .iter()
        .enumerate()
        .filter(|(index, used)| fresh[*index] && !**used)
        .map(|(index, _)| index)
        .collect();
    report
}

/// Every blob of a commit or tag, in `git ls-tree` order.
pub fn read_revision(rev: &str) -> Result<Vec<(String, Vec<u8>)>, String> {
    let listed = Command::new("git")
        .args(["ls-tree", "-r", "-z", rev])
        .output()
        .map_err(|e| format!("git ls-tree: {e}"))?;
    if !listed.status.success() {
        return Err(format!(
            "git ls-tree {rev} failed: {rev} is not a commit or tag in this repository"
        ));
    }
    let mut entries: Vec<(String, String)> = Vec::new();
    for record in listed
        .stdout
        .split(|byte| *byte == 0)
        .filter(|r| !r.is_empty())
    {
        let Some(tab) = record.iter().position(|byte| *byte == b'\t') else {
            continue;
        };
        let meta = String::from_utf8_lossy(&record[..tab]);
        let path = String::from_utf8_lossy(&record[tab + 1..]).into_owned();
        let mut parts = meta.split_whitespace();
        let _mode = parts.next();
        let kind = parts.next();
        let oid = parts.next();
        // A submodule is a commit, not a blob; there is no content to read.
        if kind == Some("blob")
            && let Some(oid) = oid
        {
            entries.push((path, oid.to_string()));
        }
    }
    read_blobs(&entries)
}

/// The contents of every object in one `git cat-file --batch` process, so a
/// whole repository is read without one process per file.
fn read_blobs(entries: &[(String, String)]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let mut child = Command::new("git")
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("git cat-file: {e}"))?;
    let mut input = child.stdin.take().ok_or("git cat-file: no input pipe")?;
    let mut output = BufReader::new(child.stdout.take().ok_or("git cat-file: no output pipe")?);
    let mut files = Vec::with_capacity(entries.len());
    for (path, oid) in entries {
        writeln!(input, "{oid}").map_err(|e| format!("git cat-file: {e}"))?;
        input.flush().map_err(|e| format!("git cat-file: {e}"))?;
        let mut header = String::new();
        output
            .read_line(&mut header)
            .map_err(|e| format!("git cat-file: {e}"))?;
        let fields: Vec<&str> = header.trim_end().split(' ').collect();
        if fields.len() < 3 || fields[1] != "blob" {
            return Err(format!(
                "git cat-file: {oid} for {path} did not answer with a blob ({})",
                header.trim_end()
            ));
        }
        let size: usize = fields[2]
            .parse()
            .map_err(|e| format!("git cat-file: {oid} size: {e}"))?;
        let mut bytes = vec![0u8; size];
        output
            .read_exact(&mut bytes)
            .map_err(|e| format!("git cat-file: {path}: {e}"))?;
        // Every batch answer ends with one newline after its content.
        let mut newline = [0u8; 1];
        output
            .read_exact(&mut newline)
            .map_err(|e| format!("git cat-file: {path}: {e}"))?;
        files.push((path.clone(), bytes));
    }
    drop(input);
    let status = child.wait().map_err(|e| format!("git cat-file: {e}"))?;
    if !status.success() {
        return Err("git cat-file exited with an error".into());
    }
    Ok(files)
}
