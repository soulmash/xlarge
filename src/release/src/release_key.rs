//! The release key check (spec 234): the release a
//! revision names must carry its four public keys — on each side, Ed25519
//! (Minisign) and ML-DSA-87, a current key and a standby — and the get scripts
//! must expect the same current keys beside them before v0.1.0 can be
//! published.
//!
//! This reads a commit, not the working tree: an uncommitted key is not part
//! of the release. It never reads, creates or asks for a secret key.

use minisign_verify::PublicKey;
use xlarge_harbor::signature::{mldsa_key_id, parse_mldsa_key};

use crate::public_scan::read_revision;

/// The file that carries the keys the harbor binary checks a release against.
pub const UPDATE_SOURCE: &str = "src/harbor/src/update.rs";

/// The Ed25519 public key file the get scripts expect beside them.
pub const GET_KEY: &str = "deploy/get/xlarge.pub";

/// The ML-DSA-87 public key file shipped beside the get scripts, for a person
/// who checks a `.mldsa` by hand (docs/installer.md).
pub const GET_MLDSA_KEY: &str = "deploy/get/xlarge.mldsa.pub";

/// The current Ed25519 key's constant.
pub const ED25519_CURRENT: &str = "RELEASE_PUBLIC_KEY";
/// The standby Ed25519 key's constant.
pub const ED25519_STANDBY: &str = "RELEASE_STANDBY_PUBLIC_KEY";
/// The current ML-DSA-87 key's constant.
pub const MLDSA_CURRENT: &str = "RELEASE_MLDSA_PUBLIC_KEY";
/// The standby ML-DSA-87 key's constant.
pub const MLDSA_STANDBY: &str = "RELEASE_MLDSA_STANDBY_PUBLIC_KEY";

/// What the check found, for the line a person reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// The revision that was judged.
    pub revision: String,
    /// The current Ed25519 key that revision carries.
    pub key: String,
    /// The id of the current ML-DSA-87 key (spec 234's `key:` line).
    pub mldsa_key_id: String,
}

impl Checked {
    /// The success line.
    pub fn describe(&self) -> String {
        format!(
            "release-key-check: {} carries its four release keys (Ed25519 and ML-DSA-87 {}, each with a standby), and {} and {} match the current ones",
            self.revision, self.mldsa_key_id, GET_KEY, GET_MLDSA_KEY
        )
    }
}

/// Judge a revision: the four carried keys are present and well formed, each
/// standby differs from its current key, and the get scripts' two `.pub`
/// files hold the current ones.
pub fn check_revision(rev: &str) -> Result<Checked, String> {
    let files = read_revision(rev)?;
    let update = file(&files, UPDATE_SOURCE).ok_or_else(|| {
        format!("{UPDATE_SOURCE} is not in {rev}; there is no release key to judge")
    })?;
    let text = String::from_utf8_lossy(update);
    let carried = |name: &str| -> Result<String, String> {
        let value = constant_literal(&text, name)
            .map_err(|why| format!("{UPDATE_SOURCE} in {rev}: {why}"))?;
        if value.trim().is_empty() {
            let hint = if name.contains("MLDSA") {
                "Make the ML-DSA-87 key pair outside the tree with just release-keygen"
            } else {
                "Make the Minisign key pair outside the tree with minisign -G"
            };
            return Err(format!(
                "{name} is empty in {rev}; an update and the get scripts can verify nothing. {hint} and write its public half here{}",
                match name {
                    ED25519_CURRENT => format!(" and in {GET_KEY}"),
                    MLDSA_CURRENT => format!(" and in {GET_MLDSA_KEY}"),
                    _ => String::new(),
                }
            ));
        }
        Ok(value)
    };
    let shipped = |path: &str| -> Result<String, String> {
        let bytes = file(&files, path).ok_or_else(|| {
            format!("{path} is not in {rev}; the get scripts have no key beside them")
        })?;
        let text = String::from_utf8_lossy(bytes).to_string();
        if text.trim().is_empty() {
            return Err(format!(
                "{path} in {rev} is empty; the get scripts can verify nothing"
            ));
        }
        Ok(text)
    };
    let minisign = |what: &str, value: &str| {
        parse_key(value).map_err(|why| {
            format!("{what} in {rev} is not a well-formed minisign public key: {why}")
        })
    };
    let mldsa = |what: &str, value: &str| {
        parse_mldsa_key(value).map_err(|why| {
            format!("{what} in {rev} is not a well-formed ML-DSA-87 public key: {why}")
        })
    };

    // Ed25519: the current key, the .pub beside the get scripts, the standby.
    let value = carried(ED25519_CURRENT)?;
    let current = minisign(ED25519_CURRENT, &value)?;
    let expected = minisign(GET_KEY, &shipped(GET_KEY)?)?;
    if current != expected {
        return Err(format!(
            "{GET_KEY} in {rev} holds a different key from {ED25519_CURRENT} in {UPDATE_SOURCE}; the install scripts and the updater would check two different keys"
        ));
    }
    let standby = minisign(ED25519_STANDBY, &carried(ED25519_STANDBY)?)?;
    if standby == current {
        return Err(format!(
            "{ED25519_STANDBY} in {rev} is the current key again; a standby must be a second key pair"
        ));
    }

    // ML-DSA-87: the same three steps.
    let current_mldsa = mldsa(MLDSA_CURRENT, &carried(MLDSA_CURRENT)?)?;
    let expected_mldsa = mldsa(GET_MLDSA_KEY, &shipped(GET_MLDSA_KEY)?)?;
    if current_mldsa != expected_mldsa {
        return Err(format!(
            "{GET_MLDSA_KEY} in {rev} holds a different key from {MLDSA_CURRENT} in {UPDATE_SOURCE}; a hand check and the updater would check two different keys"
        ));
    }
    let standby_mldsa = mldsa(MLDSA_STANDBY, &carried(MLDSA_STANDBY)?)?;
    if standby_mldsa == current_mldsa {
        return Err(format!(
            "{MLDSA_STANDBY} in {rev} is the current key again; a standby must be a second key pair"
        ));
    }

    Ok(Checked {
        revision: rev.to_string(),
        key: value,
        mldsa_key_id: mldsa_key_id(&current_mldsa),
    })
}

fn file<'a>(files: &'a [(String, Vec<u8>)], path: &str) -> Option<&'a [u8]> {
    files
        .iter()
        .find(|(found, _)| found == path)
        .map(|(_, bytes)| bytes.as_slice())
}

/// The value of the `pub const <name>:` declaration, read as a Rust string
/// literal so an escaped newline and a line continuation read the way the
/// compiler reads them.
fn constant_literal(text: &str, name: &str) -> Result<String, String> {
    let declaration = format!("pub const {name}:");
    let at = text
        .find(&declaration)
        .ok_or_else(|| format!("there is no pub const {name}"))?;
    let after = &text[at + declaration.len()..];
    let equals = after
        .find('=')
        .ok_or_else(|| format!("the declaration of {name} has no value"))?;
    let rest = after[equals + 1..].trim_start();
    let Some(rest) = rest.strip_prefix('"') else {
        return Err(format!("the value of {name} is not a string literal"));
    };
    let mut chars = rest.chars().peekable();
    let mut out = String::new();
    loop {
        let Some(c) = chars.next() else {
            return Err("the string literal does not end".to_string());
        };
        match c {
            '"' => return Ok(out),
            '\n' | '\r' => {
                return Err("the string literal has a raw newline; write it with an escape or a line continuation".to_string());
            }
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('0') => out.push('\0'),
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('\n') => {
                    while chars.peek().is_some_and(|c| c.is_whitespace()) {
                        chars.next();
                    }
                }
                Some('\r') => {
                    while chars.peek().is_some_and(|c| c.is_whitespace()) {
                        chars.next();
                    }
                }
                Some(other) => return Err(format!("the string literal has an escape \\{other}")),
                None => return Err("the string literal does not end".to_string()),
            },
            _ => out.push(c),
        }
    }
}

/// A public key is either the bare base64 the product ships or a .pub file
/// with its comment line above it. Only the key line is compared, so a
/// different comment does not make it a different key.
fn parse_key(text: &str) -> Result<PublicKey, String> {
    let text = text.trim();
    let mut lines = text.lines();
    let first = lines
        .next()
        .ok_or_else(|| "it is empty".to_string())?
        .trim();
    let key = match lines.next() {
        Some(second) => second.trim(),
        None => first,
    };
    if key.is_empty() {
        return Err("it holds no key".to_string());
    }
    PublicKey::from_base64(key).map_err(|error| error.to_string())
}
