//! A release's two detached signatures (ADR 0044 decision 4, spec 234).
//!
//! Every release artefact (`release.json`, `xlarge`, `xlarge.exe`) carries an
//! Ed25519 signature in Minisign's `<artefact>.sig` and an ML-DSA-87 (FIPS 204)
//! signature in `<artefact>.mldsa`, and both must hold. Which sides are
//! required is compiled in ([`REQUIRED_SIDES`]), never read from a file: no
//! flag and no header drops one. The public keys travel inside this binary;
//! nothing is fetched to check a signature and nothing is sent anywhere.

use std::path::{Path, PathBuf};

use aws_lc_rs::signature::{ML_DSA_87, UnparsedPublicKey};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::Error;

/// One algorithm a release is signed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Ed25519, in Minisign's pre-hashed format: `<artefact>.sig`.
    Ed25519,
    /// ML-DSA-87, pure, with the empty context: `<artefact>.mldsa`.
    MlDsa87,
}

/// The sides every release must carry, in the order an error names them.
/// SLH-DSA (FIPS 205) joins this list, and a `.slhdsa` file, without a format
/// change once the crypto the tree builds ships it (spec 234, design 8).
pub const REQUIRED_SIDES: [Side; 2] = [Side::Ed25519, Side::MlDsa87];

impl Side {
    /// The algorithm's name, as a person and the `algorithm:` line write it.
    pub fn algorithm(self) -> &'static str {
        match self {
            Side::Ed25519 => "Ed25519",
            Side::MlDsa87 => MLDSA_ALGORITHM,
        }
    }

    /// What follows the artefact's name in its signature file's name.
    pub fn suffix(self) -> &'static str {
        match self {
            Side::Ed25519 => ".sig",
            Side::MlDsa87 => ".mldsa",
        }
    }

    /// The side as an error names it: `ML-DSA-87 (.mldsa)`.
    pub fn name(self) -> String {
        format!("{} ({})", self.algorithm(), self.suffix())
    }

    /// The signature file beside `artefact`.
    pub fn path_beside(self, artefact: &Path) -> PathBuf {
        PathBuf::from(format!("{}{}", artefact.display(), self.suffix()))
    }
}

/// The ML-DSA level this binary requires. A `.mldsa` file naming any other
/// is refused, whatever it signs (no downgrade by header).
pub const MLDSA_ALGORITHM: &str = "ML-DSA-87";

/// The first line of a `.mldsa` file.
pub const MLDSA_HEADER: &str = "xlarge-signature v1";

/// The raw ML-DSA-87 public key's length in bytes.
pub const MLDSA_PUBLIC_KEY_LEN: usize = 2592;

/// The raw ML-DSA-87 signature's length in bytes.
pub const MLDSA_SIGNATURE_LEN: usize = 4627;

/// The DER prefix, in base64, that makes a raw ML-DSA-87 public key a
/// `SubjectPublicKeyInfo` (OID 2.16.840.1.101.3.4.3.19), for the hand check
/// with OpenSSL that `docs/installer.md` shows.
pub const MLDSA_SPKI_PREFIX_BASE64: &str = "MIIKMjALBglghkgBZQMEAxMDggohAA==";

/// The public keys a release is checked against: on each side the current key
/// first, then the standby. A side verifies against either (spec 234, design 7).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseKeys {
    /// Minisign public keys, the bare base64 or a `.pub` file's text.
    pub ed25519: Vec<String>,
    /// ML-DSA-87 public keys, the base64 of the raw key.
    pub mldsa: Vec<String>,
}

impl ReleaseKeys {
    /// The four keys this binary carries ([`crate::update::RELEASE_PUBLIC_KEY`]
    /// and its neighbours). An empty constant is left out.
    pub fn built_in() -> Self {
        use crate::update::{
            RELEASE_MLDSA_PUBLIC_KEY, RELEASE_MLDSA_STANDBY_PUBLIC_KEY, RELEASE_PUBLIC_KEY,
            RELEASE_STANDBY_PUBLIC_KEY,
        };
        Self::new(
            [RELEASE_PUBLIC_KEY, RELEASE_STANDBY_PUBLIC_KEY],
            [RELEASE_MLDSA_PUBLIC_KEY, RELEASE_MLDSA_STANDBY_PUBLIC_KEY],
        )
    }

    /// Keys from text, a blank one left out.
    pub fn new<'a>(
        ed25519: impl IntoIterator<Item = &'a str>,
        mldsa: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        fn kept<'k>(keys: impl IntoIterator<Item = &'k str>) -> Vec<String> {
            keys.into_iter()
                .filter(|key| !key.trim().is_empty())
                .map(str::to_string)
                .collect()
        }
        Self {
            ed25519: kept(ed25519),
            mldsa: kept(mldsa),
        }
    }

    /// True when a required side has no key. Such a build cannot check a
    /// release, so it refuses every one.
    pub fn is_empty(&self) -> bool {
        REQUIRED_SIDES
            .iter()
            .any(|side| self.of(*side).iter().all(|key| key.trim().is_empty()))
    }

    fn of(&self, side: Side) -> &[String] {
        match side {
            Side::Ed25519 => &self.ed25519,
            Side::MlDsa87 => &self.mldsa,
        }
    }
}

/// The signature files of one artefact, as their text; `None` for a file that
/// is not there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Signatures {
    /// `<artefact>.sig`.
    pub ed25519: Option<String>,
    /// `<artefact>.mldsa`.
    pub mldsa: Option<String>,
}

impl Signatures {
    /// The files beside `artefact`. A missing or unreadable one is `None`,
    /// which [`verify_release`] refuses by name.
    pub fn beside(artefact: &Path) -> Self {
        let read = |side: Side| std::fs::read_to_string(side.path_beside(artefact)).ok();
        Self {
            ed25519: read(Side::Ed25519),
            mldsa: read(Side::MlDsa87),
        }
    }

    /// One side's text.
    pub fn of(&self, side: Side) -> Option<&str> {
        match side {
            Side::Ed25519 => self.ed25519.as_deref(),
            Side::MlDsa87 => self.mldsa.as_deref(),
        }
    }
}

/// Verify an artefact's bytes against both of its signatures. Every caller
/// that takes a release goes through here: update and install
/// ([`crate::update::read_signed`]), harbor's own binary
/// ([`crate::release::self_update`]) and the copy to a server
/// ([`crate::fleet::place_signed`]). The error names every side that failed.
pub fn verify_release(
    content: &[u8],
    signatures: &Signatures,
    keys: &ReleaseKeys,
) -> Result<(), Error> {
    let failed: Vec<String> = REQUIRED_SIDES
        .iter()
        .filter_map(|side| {
            let outcome = match side {
                Side::Ed25519 => verify_ed25519(content, signatures.of(*side), keys.of(*side)),
                Side::MlDsa87 => verify_mldsa(content, signatures.of(*side), keys.of(*side)),
            };
            outcome.err().map(|why| format!("{}: {why}", side.name()))
        })
        .collect();
    if failed.is_empty() {
        return Ok(());
    }
    Err(Error::Signature(format!(
        "both must hold. {}",
        failed.join("; ")
    )))
}

/// Verify an artefact on disk with its two signature files beside it.
pub fn verify_release_file(artefact: &Path, keys: &ReleaseKeys) -> Result<(), Error> {
    let bytes = std::fs::read(artefact).map_err(|source| Error::Io {
        path: artefact.to_path_buf(),
        source,
    })?;
    verify_release(&bytes, &Signatures::beside(artefact), keys)
}

const MISSING: &str = "the signature file is missing";

/// Only pre-hashed Minisign signatures are accepted: that is what the release
/// tooling writes, and the legacy mode is a weaker, older format.
fn verify_ed25519(content: &[u8], text: Option<&str>, keys: &[String]) -> Result<(), String> {
    let text = text.ok_or(MISSING)?;
    let signature = Signature::decode(text)
        .map_err(|error| format!("it is not a Minisign signature: {error}"))?;
    let carried = keys
        .iter()
        .filter(|key| !key.trim().is_empty())
        .map(|key| parse_ed25519_key(key))
        .collect::<Result<Vec<_>, _>>()?;
    if carried.is_empty() {
        return Err("this build carries no Ed25519 key".into());
    }
    let mut mismatch = None;
    for key in &carried {
        match key.verify(content, &signature, false) {
            Ok(()) => return Ok(()),
            Err(minisign_verify::Error::UnexpectedKeyId) => {}
            Err(error) => mismatch = Some(error.to_string()),
        }
    }
    Err(mismatch.unwrap_or_else(|| {
        "it is signed by a key this binary does not carry (neither the current nor the standby)"
            .into()
    }))
}

/// A Minisign public key is either the bare base64 the product ships or a
/// `.pub` file with its comment line above it. Both are read here.
pub fn parse_ed25519_key(text: &str) -> Result<PublicKey, String> {
    let text = text.trim();
    let result = if text.lines().count() >= 2 {
        PublicKey::decode(text)
    } else {
        PublicKey::from_base64(text)
    };
    result.map_err(|error| format!("a carried key is not a Minisign public key: {error}"))
}

fn verify_mldsa(content: &[u8], text: Option<&str>, keys: &[String]) -> Result<(), String> {
    let text = text.ok_or(MISSING)?;
    let signature = MldsaSignature::parse(text)?;
    let carried = keys
        .iter()
        .filter(|key| !key.trim().is_empty())
        .map(|key| parse_mldsa_key(key))
        .collect::<Result<Vec<_>, _>>()?;
    if carried.is_empty() {
        return Err("this build carries no ML-DSA-87 key".into());
    }
    let key = carried
        .iter()
        .find(|key| mldsa_key_id(key) == signature.key_id)
        .ok_or_else(|| {
            format!(
                "it is signed by key {}, which this binary does not carry (neither the current nor the standby)",
                signature.key_id
            )
        })?;
    UnparsedPublicKey::new(&ML_DSA_87, key)
        .verify(content, &signature.signature)
        .map_err(|_| "the signature does not match the file".to_string())
}

/// The raw bytes of an ML-DSA-87 public key, from the base64 the binary
/// carries and `deploy/get/xlarge.mldsa.pub` holds.
pub fn parse_mldsa_key(text: &str) -> Result<Vec<u8>, String> {
    let raw = STANDARD
        .decode(text.trim())
        .map_err(|error| format!("a carried ML-DSA-87 key is not base64: {error}"))?;
    if raw.len() != MLDSA_PUBLIC_KEY_LEN {
        return Err(format!(
            "a carried ML-DSA-87 key is {} bytes, not {MLDSA_PUBLIC_KEY_LEN}",
            raw.len()
        ));
    }
    UnparsedPublicKey::new(&ML_DSA_87, &raw)
        .parse()
        .map_err(|_| "a carried ML-DSA-87 key is not a public key".to_string())?;
    Ok(raw)
}

/// The base64 of a raw ML-DSA-87 public key, as a binary carries it and
/// `deploy/get/xlarge.mldsa.pub` holds it.
pub fn mldsa_public_text(raw_public_key: &[u8]) -> String {
    STANDARD.encode(raw_public_key)
}

/// A key's id: the first eight bytes of SHA-256 of the raw public key, as
/// sixteen lowercase hex digits.
pub fn mldsa_key_id(raw_public_key: &[u8]) -> String {
    hex::encode(&Sha256::digest(raw_public_key)[..8])
}

/// One `.mldsa` file, read strictly: four lines in this order, nothing else.
///
/// ```text
/// xlarge-signature v1
/// algorithm: ML-DSA-87
/// key: <16 hex>
/// signature: <base64 of the raw 4,627-byte signature>
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MldsaSignature {
    /// The id of the key that signed, [`mldsa_key_id`].
    pub key_id: String,
    /// The raw signature.
    pub signature: Vec<u8>,
}

impl MldsaSignature {
    /// Read a `.mldsa` file's text. A wrong order, an unknown line, a second
    /// signature or another algorithm is refused.
    pub fn parse(text: &str) -> Result<Self, String> {
        let body = text.strip_suffix('\n').unwrap_or(text);
        let lines: Vec<&str> = body.split('\n').collect();
        if lines.first() != Some(&MLDSA_HEADER) {
            return Err(format!(
                "it is not an ML-DSA signature file: its first line is not \"{MLDSA_HEADER}\""
            ));
        }
        if lines.len() != 4 {
            return Err(format!(
                "it holds {} lines; a .mldsa file holds exactly four, and one signature",
                lines.len()
            ));
        }
        let field = |index: usize, name: &str| {
            lines[index]
                .strip_prefix(name)
                .and_then(|rest| rest.strip_prefix(": "))
                .ok_or_else(|| format!("line {} is not \"{name}: ...\"", index + 1))
        };
        let algorithm = field(1, "algorithm")?;
        if algorithm != MLDSA_ALGORITHM {
            return Err(format!(
                "it is signed with {algorithm}, and this binary requires {MLDSA_ALGORITHM}"
            ));
        }
        let key_id = field(2, "key")?;
        if key_id.len() != 16
            || !key_id
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err("the key line is not sixteen lowercase hex digits".into());
        }
        let signature = STANDARD
            .decode(field(3, "signature")?)
            .map_err(|error| format!("the signature line is not base64: {error}"))?;
        if signature.len() != MLDSA_SIGNATURE_LEN {
            return Err(format!(
                "the signature is {} bytes, not the {MLDSA_SIGNATURE_LEN} of {MLDSA_ALGORITHM}",
                signature.len()
            ));
        }
        Ok(Self {
            key_id: key_id.to_string(),
            signature,
        })
    }

    /// The file's text, as the release tooling writes it.
    pub fn render(&self) -> String {
        render_mldsa(MLDSA_ALGORITHM, &self.key_id, &self.signature)
    }
}

/// A `.mldsa` file's text for any algorithm name. Only the signer and a test
/// of the downgrade refusal write another name than [`MLDSA_ALGORITHM`].
pub fn render_mldsa(algorithm: &str, key_id: &str, signature: &[u8]) -> String {
    format!(
        "{MLDSA_HEADER}\nalgorithm: {algorithm}\nkey: {key_id}\nsignature: {}\n",
        STANDARD.encode(signature)
    )
}

#[cfg(test)]
mod tests;
