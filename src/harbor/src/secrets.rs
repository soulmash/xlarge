//! The backup passphrase (spec 182, task 8).
//!
//! Secrets in a backup are sealed with AES-256-GCM. The key is PBKDF2-HMAC-SHA256
//! of the passphrase, from `aws-lc-rs`, the crypto the workspace already builds.
//! A wrong passphrase does not open the file. The passphrase itself is never
//! written.

use std::num::NonZeroU32;

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use aws_lc_rs::pbkdf2;
use serde::{Deserialize, Serialize};

use crate::Error;

/// How many times the passphrase is stretched. One hundred thousand is the
/// count this build uses; a test may pass a smaller one to [`seal_with`].
pub const ITERATIONS: u32 = 100_000;

const SALT_LEN: usize = 16;
const KEY_LEN: usize = 32;
const AAD: &[u8] = b"xlarge/backup-secrets/v1";

/// One sealed bundle. The passphrase is not in it.
#[derive(Debug, Serialize, Deserialize)]
struct Envelope {
    version: u8,
    kdf: String,
    iterations: u32,
    salt: String,
    nonce: String,
    ciphertext: String,
}

/// One named secret inside a bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretFile {
    /// A file name, such as `db_password`. No slash.
    pub name: String,
    /// The bytes.
    pub bytes: Vec<u8>,
}

/// Seal `files` with the build's iteration count.
pub fn seal(passphrase: &str, files: &[SecretFile]) -> Result<Vec<u8>, Error> {
    seal_with(passphrase, files, ITERATIONS)
}

/// Seal `files`. `iterations` is at least 1.
pub fn seal_with(
    passphrase: &str,
    files: &[SecretFile],
    iterations: u32,
) -> Result<Vec<u8>, Error> {
    let passphrase = passphrase.trim();
    if passphrase.is_empty() {
        return Err(Error::Usage("the backup passphrase is empty".into()));
    }
    let iterations = NonZeroU32::new(iterations)
        .ok_or_else(|| Error::Usage("the passphrase stretch count is zero".into()))?;
    let plain = pack(files)?;
    let mut salt = [0u8; SALT_LEN];
    let mut nonce_bytes = [0u8; NONCE_LEN];
    fill(&mut salt)?;
    fill(&mut nonce_bytes)?;
    let key = derive(passphrase, &salt, iterations);
    let mut body = plain;
    seal_body(&key, &nonce_bytes, &mut body)?;
    let envelope = Envelope {
        version: 1,
        kdf: "pbkdf2-hmac-sha256".into(),
        iterations: iterations.get(),
        salt: hex::encode(salt),
        nonce: hex::encode(nonce_bytes),
        ciphertext: hex::encode(body),
    };
    Ok(serde_json::to_vec_pretty(&envelope)?)
}

/// Open a bundle sealed by [`seal`] or [`seal_with`].
pub fn open(passphrase: &str, sealed: &[u8]) -> Result<Vec<SecretFile>, Error> {
    let passphrase = passphrase.trim();
    if passphrase.is_empty() {
        return Err(Error::Usage("the backup passphrase is empty".into()));
    }
    let envelope: Envelope = serde_json::from_slice(sealed).map_err(|_| {
        Error::Usage("the sealed secrets are not a backup this build can read".into())
    })?;
    if envelope.version != 1 || envelope.kdf != "pbkdf2-hmac-sha256" {
        return Err(Error::Usage(
            "the sealed secrets are not a backup this build can read".into(),
        ));
    }
    let salt = decode("salt", &envelope.salt, SALT_LEN)?;
    let nonce = decode("nonce", &envelope.nonce, NONCE_LEN)?;
    let mut body = hex::decode(&envelope.ciphertext).map_err(|_| {
        Error::Usage("the sealed secrets are not a backup this build can read".into())
    })?;
    let iterations = NonZeroU32::new(envelope.iterations).ok_or_else(|| {
        Error::Usage("the sealed secrets are not a backup this build can read".into())
    })?;
    let key = derive(passphrase, &salt, iterations);
    let opened = open_body(&key, &nonce, &mut body)?;
    unpack(&opened)
}

fn derive(passphrase: &str, salt: &[u8], iterations: NonZeroU32) -> [u8; KEY_LEN] {
    let mut key = [0u8; KEY_LEN];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iterations,
        salt,
        passphrase.as_bytes(),
        &mut key,
    );
    key
}

fn seal_body(key: &[u8], nonce: &[u8], body: &mut Vec<u8>) -> Result<(), Error> {
    let unbound = UnboundKey::new(&AES_256_GCM, key)
        .map_err(|_| Error::Usage("the backup key could not be made".into()))?;
    let sealing = LessSafeKey::new(unbound);
    let nonce = Nonce::try_assume_unique_for_key(nonce)
        .map_err(|_| Error::Usage("the backup key could not be made".into()))?;
    sealing
        .seal_in_place_append_tag(nonce, Aad::from(AAD), body)
        .map_err(|_| Error::Usage("the secrets could not be sealed".into()))
}

fn open_body(key: &[u8], nonce: &[u8], body: &mut [u8]) -> Result<Vec<u8>, Error> {
    let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| refused())?;
    let sealing = LessSafeKey::new(unbound);
    let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| refused())?;
    let opened = sealing
        .open_in_place(nonce, Aad::from(AAD), body)
        .map_err(|_| refused())?;
    Ok(opened.to_vec())
}

fn refused() -> Error {
    Error::Usage("the passphrase does not open these secrets".into())
}

fn fill(bytes: &mut [u8]) -> Result<(), Error> {
    getrandom::fill(bytes)
        .map_err(|_| Error::System("the operating system has no random source".into()))
}

fn decode(name: &str, text: &str, len: usize) -> Result<Vec<u8>, Error> {
    let bytes = hex::decode(text).map_err(|_| {
        Error::Usage("the sealed secrets are not a backup this build can read".into())
    })?;
    if bytes.len() != len {
        return Err(Error::Usage(format!(
            "the sealed secrets have a {name} of the wrong length"
        )));
    }
    Ok(bytes)
}

fn pack(files: &[SecretFile]) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    for file in files {
        if !valid_name(&file.name) {
            return Err(Error::Usage(format!(
                "a secret name is a file name, not {}",
                file.name
            )));
        }
        push_len(&mut out, file.name.len())?;
        out.extend(file.name.as_bytes());
        push_len(&mut out, file.bytes.len())?;
        out.extend(&file.bytes);
    }
    Ok(out)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
        && name != "."
        && name != ".."
}

fn push_len(out: &mut Vec<u8>, len: usize) -> Result<(), Error> {
    let len =
        u32::try_from(len).map_err(|_| Error::Usage("a secret is too large to seal".into()))?;
    out.extend(len.to_be_bytes());
    Ok(())
}

fn unpack(bytes: &[u8]) -> Result<Vec<SecretFile>, Error> {
    let mut files = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let (name_len, next) = take_len(rest)?;
        rest = next;
        if rest.len() < name_len {
            return Err(refused());
        }
        let (name, next) = rest.split_at(name_len);
        rest = next;
        let name = String::from_utf8(name.to_vec()).map_err(|_| refused())?;
        if !valid_name(&name) {
            return Err(refused());
        }
        let (body_len, next) = take_len(rest)?;
        rest = next;
        if rest.len() < body_len {
            return Err(refused());
        }
        let (body, next) = rest.split_at(body_len);
        rest = next;
        files.push(SecretFile {
            name,
            bytes: body.to_vec(),
        });
    }
    Ok(files)
}

fn take_len(bytes: &[u8]) -> Result<(usize, &[u8]), Error> {
    if bytes.len() < 4 {
        return Err(refused());
    }
    let (len, rest) = bytes.split_at(4);
    let len = u32::from_be_bytes([len[0], len[1], len[2], len[3]]) as usize;
    Ok((len, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<SecretFile> {
        vec![
            SecretFile {
                name: "db_password".into(),
                bytes: b"db-secret".to_vec(),
            },
            SecretFile {
                name: "admin_password".into(),
                bytes: b"admin-secret".to_vec(),
            },
        ]
    }

    #[test]
    fn a_passphrase_opens_what_it_sealed_and_another_does_not() {
        let sealed = seal_with("correct horse", &sample(), 2_000).expect("sealed");
        let opened = open("correct horse", &sealed).expect("opened");
        assert_eq!(opened, sample());
        assert!(open("wrong horse", &sealed).is_err());
        assert!(seal_with("  ", &sample(), 2_000).is_err());
        let mut tampered = sealed.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        assert!(open("correct horse", &tampered).is_err());
    }

    #[test]
    fn the_build_count_seals_a_secret() {
        let sealed = seal("office passphrase", &sample()).expect("sealed");
        let text = String::from_utf8(sealed.clone()).expect("json");
        assert!(text.contains("pbkdf2-hmac-sha256"));
        assert!(!text.contains("office passphrase"));
        assert_eq!(
            open("office passphrase", &sealed).expect("opened"),
            sample()
        );
    }

    #[test]
    fn a_name_with_a_slash_is_refused() {
        let files = vec![SecretFile {
            name: "a/b".into(),
            bytes: b"x".to_vec(),
        }];
        assert!(seal_with("phrase", &files, 1).is_err());
    }
}
