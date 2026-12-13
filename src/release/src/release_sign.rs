//! The ML-DSA-87 half of a release's signing (spec 234, design 6): the key is
//! made and used by hand, on the maintainer's machine, offline, never in CI and
//! never in a repository. The Ed25519 half is Minisign's own (`minisign -G`,
//! `minisign -S`).
//!
//! The secret is the PKCS#8 seed, sealed the way Harbor seals backup secrets
//! (AES-256-GCM, the key PBKDF2-HMAC-SHA256 of a password,
//! [`xlarge_harbor::secrets`]). Its password is a second one: the Ed25519 and
//! ML-DSA secrets never share a password or a medium.

use std::path::{Path, PathBuf};

use aws_lc_rs::signature::{KeyPair, ML_DSA_87_SIGNING, PqdsaKeyPair};
use xlarge_harbor::secrets::{self, SecretFile};
use xlarge_harbor::signature::{
    MldsaSignature, ReleaseKeys, Side, mldsa_key_id, mldsa_public_text, parse_mldsa_key,
    verify_release_file,
};

/// The sealed secret's file name in the folder `release-keygen` writes.
pub const SEALED_FILE: &str = "xlarge-ml-dsa-87.sealed";

/// The public key's file name, the same as `deploy/get/xlarge.mldsa.pub`.
pub const PUBLIC_FILE: &str = "xlarge.mldsa.pub";

/// The one secret inside the sealed file.
const SECRET_NAME: &str = "ml-dsa-87.pkcs8";

/// The shortest password a key is sealed with.
pub const MIN_PASSWORD: usize = 12;

/// What `release-keygen` wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generated {
    /// The sealed secret key.
    pub sealed: PathBuf,
    /// The public key file: the base64 of the raw key, one line.
    pub public: PathBuf,
    /// The base64 a binary carries.
    pub public_text: String,
    /// The key id a `.mldsa` file's `key:` line names.
    pub key_id: String,
}

/// Make one ML-DSA-87 key pair and write it into `out`: the PKCS#8 seed sealed
/// with `password`, and the public key beside it. A folder inside a
/// repository, a file already there, or a short password is refused.
pub fn keygen(out: &Path, password: &str) -> Result<Generated, String> {
    check_password(password)?;
    std::fs::create_dir_all(out)
        .map_err(|error| format!("{} could not be made: {error}", out.display()))?;
    if let Some(repository) = inside_a_repository(out) {
        return Err(format!(
            "{} is inside the repository at {}; a release secret is never kept in a repository. Write it to an offline medium",
            out.display(),
            repository.display()
        ));
    }
    let sealed = out.join(SEALED_FILE);
    let public = out.join(PUBLIC_FILE);
    for path in [&sealed, &public] {
        if path.exists() {
            return Err(format!(
                "{} is already there; a key is never written over",
                path.display()
            ));
        }
    }
    let pair = PqdsaKeyPair::generate(&ML_DSA_87_SIGNING)
        .map_err(|_| "the ML-DSA-87 key could not be made".to_string())?;
    let pkcs8 = pair
        .to_pkcs8v1()
        .map_err(|_| "the ML-DSA-87 key could not be written as PKCS#8".to_string())?;
    let bundle = secrets::seal(
        password,
        &[SecretFile {
            name: SECRET_NAME.to_string(),
            bytes: pkcs8.as_ref().to_vec(),
        }],
    )
    .map_err(|error| error.to_string())?;
    write_new(&sealed, &bundle, 0o600)?;
    let raw = pair.public_key().as_ref();
    let public_text = mldsa_public_text(raw);
    write_new(&public, format!("{public_text}\n").as_bytes(), 0o644)?;
    Ok(Generated {
        sealed,
        public,
        public_text,
        key_id: mldsa_key_id(raw),
    })
}

/// Sign each artefact's bytes with the sealed key and write
/// `<artefact>.mldsa` beside it. The key must be one `keys` carries, and
/// afterwards both signatures of every artefact, the `.sig` Minisign wrote and
/// the `.mldsa` written here, must hold against `keys`, as an update will
/// check them.
pub fn sign(
    sealed: &Path,
    password: &str,
    artefacts: &[PathBuf],
    keys: &ReleaseKeys,
) -> Result<Vec<PathBuf>, String> {
    if keys.is_empty() {
        return Err(
            "this tree carries no release keys, so nothing it signs could be checked; write the four public keys into src/harbor/src/update.rs first".into(),
        );
    }
    if artefacts.is_empty() {
        return Err("name at least one artefact to sign".into());
    }
    let bundle = std::fs::read(sealed)
        .map_err(|error| format!("{} could not be read: {error}", sealed.display()))?;
    let opened = secrets::open(password, &bundle)
        .map_err(|_| format!("{} did not open with that password", sealed.display()))?;
    let pkcs8 = opened
        .iter()
        .find(|file| file.name == SECRET_NAME)
        .ok_or_else(|| format!("{} holds no ML-DSA-87 key", sealed.display()))?;
    let pair = PqdsaKeyPair::from_pkcs8(&ML_DSA_87_SIGNING, &pkcs8.bytes)
        .map_err(|_| format!("{} holds no ML-DSA-87 key", sealed.display()))?;
    let key_id = mldsa_key_id(pair.public_key().as_ref());
    let carried = keys
        .mldsa
        .iter()
        .filter_map(|key| parse_mldsa_key(key).ok())
        .any(|raw| mldsa_key_id(&raw) == key_id);
    if !carried {
        return Err(format!(
            "key {key_id} is neither the current nor the standby ML-DSA-87 key this tree carries; an update would refuse what it signs"
        ));
    }
    let mut written = Vec::new();
    for artefact in artefacts {
        let bytes = std::fs::read(artefact)
            .map_err(|error| format!("{} could not be read: {error}", artefact.display()))?;
        let mut signature = vec![0u8; ML_DSA_87_SIGNING.signature_len()];
        let length = pair
            .sign(&bytes, &mut signature)
            .map_err(|_| format!("{} could not be signed", artefact.display()))?;
        signature.truncate(length);
        let path = Side::MlDsa87.path_beside(artefact);
        let text = MldsaSignature {
            key_id: key_id.clone(),
            signature,
        }
        .render();
        std::fs::write(&path, text)
            .map_err(|error| format!("{} could not be written: {error}", path.display()))?;
        written.push(path);
    }
    for artefact in artefacts {
        verify_release_file(artefact, keys)
            .map_err(|error| format!("{}: {error}", artefact.display()))?;
    }
    Ok(written)
}

fn check_password(password: &str) -> Result<(), String> {
    if password.trim().chars().count() < MIN_PASSWORD {
        return Err(format!(
            "the password is shorter than {MIN_PASSWORD} characters"
        ));
    }
    Ok(())
}

/// The repository `path` lies in, if any: a folder above it with `.git`.
pub fn inside_a_repository(path: &Path) -> Option<PathBuf> {
    let path = path.canonicalize().ok()?;
    path.ancestors()
        .find(|folder| folder.join(".git").exists())
        .map(Path::to_path_buf)
}

fn write_new(path: &Path, bytes: &[u8], mode: u32) -> Result<(), String> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(mode);
    }
    #[cfg(not(unix))]
    let _ = mode;
    let mut file = options
        .open(path)
        .map_err(|error| format!("{} could not be written: {error}", path.display()))?;
    file.write_all(bytes)
        .map_err(|error| format!("{} could not be written: {error}", path.display()))
}
