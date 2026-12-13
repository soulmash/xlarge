//! The ML-DSA-87 release key (spec 234, design 6): `release-keygen` seals a
//! new key with a password outside any repository and never writes over one;
//! `release-sign` writes `<artefact>.mldsa` only with a key the tree carries,
//! and leaves every artefact with two signatures that hold.
//!
//! Every key here is made by the test, in a scratch folder; no product key.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use xlarge_harbor::fake::{SIGNED_MANIFEST, SIGNED_MANIFEST_KEY, SIGNED_MANIFEST_SIG};
use xlarge_harbor::signature::{ReleaseKeys, verify_release_file};
use xlarge_release::release_sign::{PUBLIC_FILE, SEALED_FILE, inside_a_repository, keygen, sign};

const KEYGEN: &str = env!("CARGO_BIN_EXE_release-keygen");
const SIGN: &str = env!("CARGO_BIN_EXE_release-sign");
const PASSWORD: &str = "correct horse battery staple";

fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "xlarge-release-sign-{}-{n}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

fn run(program: &str, args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program runs");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stdin.as_bytes())
        .expect("the password");
    child.wait_with_output().expect("it ends")
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// A signed release.json as Minisign left it: the test Ed25519 key's fixture.
fn release(folder: &Path) -> PathBuf {
    let path = folder.join("release.json");
    std::fs::write(&path, SIGNED_MANIFEST).expect("manifest");
    std::fs::write(folder.join("release.json.sig"), SIGNED_MANIFEST_SIG).expect("sig");
    path
}

fn keys_with(mldsa: &str) -> ReleaseKeys {
    ReleaseKeys {
        ed25519: vec![SIGNED_MANIFEST_KEY.to_string()],
        mldsa: vec![mldsa.to_string()],
    }
}

#[test]
fn keygen_seals_a_key_that_signs_a_release_both_sides_hold() {
    let root = scratch("good");
    let media = root.join("medium");
    let ran = run(
        KEYGEN,
        &["--out", media.to_str().expect("path")],
        &format!("{PASSWORD}\n{PASSWORD}\n"),
    );
    assert!(ran.status.success(), "{}", said(&ran));
    let out = said(&ran);
    assert!(out.contains("key id:"), "{out}");
    let sealed = media.join(SEALED_FILE);
    let public = std::fs::read_to_string(media.join(PUBLIC_FILE)).expect("public key");
    let sealed_text = std::fs::read_to_string(&sealed).expect("sealed");
    assert!(sealed_text.contains("pbkdf2-hmac-sha256"), "{sealed_text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&sealed)
            .expect("meta")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "only its owner reads the secret");
    }

    let folder = root.join("artefacts");
    std::fs::create_dir_all(&folder).expect("artefacts");
    let manifest = release(&folder);
    let keys = keys_with(public.trim());
    let written = sign(&sealed, PASSWORD, std::slice::from_ref(&manifest), &keys).expect("signed");
    assert_eq!(written, vec![folder.join("release.json.mldsa")]);
    verify_release_file(&manifest, &keys).expect("both signatures hold");
    let text = std::fs::read_to_string(&written[0]).expect("mldsa");
    assert!(
        text.starts_with("xlarge-signature v1\nalgorithm: ML-DSA-87\nkey: "),
        "{text}"
    );

    // The same key again over its own files is refused: never written over.
    let again = keygen(&media, PASSWORD).expect_err("written over");
    assert!(again.contains("already there"), "{again}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn keygen_refuses_a_repository_a_short_password_and_two_different_ones() {
    let root = scratch("refused");
    let repo = root.join("repo");
    std::fs::create_dir_all(repo.join(".git")).expect("a repository");
    let inside = repo.join("keys");
    let refused = keygen(&inside, PASSWORD).expect_err("inside a repository");
    assert!(refused.contains("never kept in a repository"), "{refused}");
    assert!(!inside.join(SEALED_FILE).exists());
    assert!(inside_a_repository(&inside).is_some());

    let short = keygen(&root.join("short"), "short").expect_err("short");
    assert!(short.contains("shorter than"), "{short}");

    let media = root.join("differ");
    let ran = run(
        KEYGEN,
        &["--out", media.to_str().expect("path")],
        &format!("{PASSWORD}\n{PASSWORD}!\n"),
    );
    assert!(!ran.status.success(), "two different passwords passed");
    assert!(said(&ran).contains("differ"), "{}", said(&ran));
    assert!(!media.join(SEALED_FILE).exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sign_refuses_a_wrong_password_a_key_not_carried_and_a_missing_sig() {
    let root = scratch("sign");
    let made = keygen(&root.join("medium"), PASSWORD).expect("made");
    let other = keygen(&root.join("other"), PASSWORD).expect("made");
    let folder = root.join("artefacts");
    std::fs::create_dir_all(&folder).expect("artefacts");
    let manifest = release(&folder);
    let artefacts = vec![manifest.clone()];

    let wrong = sign(
        &made.sealed,
        "not the password",
        &artefacts,
        &keys_with(&made.public_text),
    )
    .expect_err("wrong password");
    assert!(wrong.contains("did not open"), "{wrong}");

    let not_carried = sign(
        &made.sealed,
        PASSWORD,
        &artefacts,
        &keys_with(&other.public_text),
    )
    .expect_err("a key the tree does not carry");
    assert!(
        not_carried.contains("neither the current nor the standby"),
        "{not_carried}"
    );
    assert!(!folder.join("release.json.mldsa").exists());

    // The standby signs as well as the current key.
    let both = ReleaseKeys {
        ed25519: vec![SIGNED_MANIFEST_KEY.to_string()],
        mldsa: vec![other.public_text.clone(), made.public_text.clone()],
    };
    sign(&made.sealed, PASSWORD, &artefacts, &both).expect("the standby signs");

    // Without the Minisign .sig, the check after signing names that side.
    std::fs::remove_file(folder.join("release.json.sig")).expect("no sig");
    let unsigned = sign(&made.sealed, PASSWORD, &artefacts, &both).expect_err("no .sig");
    assert!(unsigned.contains("Ed25519 (.sig)"), "{unsigned}");
    let _ = std::fs::remove_dir_all(&root);
}

/// This tree carries no release key yet, so the signing step refuses before it
/// opens the key: nothing it signed could be checked.
#[test]
fn the_sign_step_refuses_while_this_tree_carries_no_keys() {
    let root = scratch("built-in");
    let made = keygen(&root.join("medium"), PASSWORD).expect("made");
    let manifest = release(&root);
    let ran = run(
        SIGN,
        &[
            "--key",
            made.sealed.to_str().expect("path"),
            manifest.to_str().expect("path"),
        ],
        &format!("{PASSWORD}\n"),
    );
    if ReleaseKeys::built_in().is_empty() {
        assert!(!ran.status.success(), "{}", said(&ran));
        assert!(
            said(&ran).contains("carries no release keys"),
            "{}",
            said(&ran)
        );
        assert!(!root.join("release.json.mldsa").exists());
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// The hand check docs/installer.md shows, run as written (the block after its
/// mldsa-hand-check marker), on an artefact this test signs, when the
/// `openssl` on this machine knows ML-DSA-87 (3.5 or newer). A changed byte
/// fails it. The files stay in the target folder, for another OpenSSL.
#[test]
fn the_hand_check_in_the_docs_verifies_with_openssl() {
    let doc = include_str!("../../../docs/installer.md");
    let block = doc
        .split("<!-- mldsa-hand-check -->")
        .nth(1)
        .and_then(|rest| rest.split("\u{60}\u{60}\u{60}sh\n").nth(1))
        .and_then(|rest| rest.split("\u{60}\u{60}\u{60}").next())
        .expect("docs/installer.md has the hand check block");
    let root = scratch("hand-check");
    let made = keygen(&root.join("medium"), PASSWORD).expect("made");
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mldsa-hand-check");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("folder");
    // The Ed25519 fixture's bytes, named as the binary: `release-sign` checks
    // both sides after it signs.
    let binary = folder.join("xlarge");
    std::fs::write(&binary, SIGNED_MANIFEST).expect("artefact");
    std::fs::write(folder.join("xlarge.sig"), SIGNED_MANIFEST_SIG).expect("sig");
    std::fs::write(
        folder.join("xlarge.mldsa.pub"),
        format!("{}\n", made.public_text),
    )
    .expect("public key");
    sign(
        &made.sealed,
        PASSWORD,
        std::slice::from_ref(&binary),
        &keys_with(&made.public_text),
    )
    .expect("signed");
    let _ = std::fs::remove_dir_all(&root);

    let knows = Command::new("openssl")
        .args(["list", "-signature-algorithms"])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).contains("ML-DSA-87"))
        .unwrap_or(false);
    if !knows {
        eprintln!("no openssl that knows ML-DSA-87 here; the hand check was not run");
        return;
    }
    let hand = |name: &str| {
        Command::new("sh")
            .args(["-c", block])
            .current_dir(&folder)
            .output()
            .unwrap_or_else(|error| panic!("{name}: sh runs: {error}"))
    };
    let good = hand("good");
    assert!(good.status.success(), "{}", said(&good));
    assert!(
        said(&good).contains("Signature Verified Successfully"),
        "{}",
        said(&good)
    );

    let mut changed = SIGNED_MANIFEST.as_bytes().to_vec();
    changed[0] ^= 1;
    std::fs::write(&binary, changed).expect("changed");
    let bad = hand("changed");
    assert!(
        !bad.status.success(),
        "a changed byte passed: {}",
        said(&bad)
    );
    std::fs::write(&binary, SIGNED_MANIFEST).expect("put back");
}
