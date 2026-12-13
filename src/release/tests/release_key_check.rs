//! The release key check (spec 234), on throwaway
//! repositories: an empty or malformed release key on either side (Ed25519
//! and ML-DSA-87), a missing public key file, a different key and a missing or
//! repeated standby are refused; four good keys and matching files pass; and
//! the commit is judged, not the working tree.
//!
//! The Ed25519 keys are fixed public test keys (the first from the
//! minisign-verify test suite); the ML-DSA-87 keys are grown in the test from
//! fixed seeds. No secret key is kept, and no product key is used.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use xlarge_harbor::fake::mldsa_test_public;

const BIN: &str = env!("CARGO_BIN_EXE_release-key-check");
const GOOD: &str = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
const OTHER: &str = "RWQRIjNEVWZ3iKqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq";
const STANDBY: &str = "RWRRUlNUVVZXWDMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMz";
const KEY_FILE: &str = "deploy/get/xlarge.pub";
const MLDSA_FILE: &str = "deploy/get/xlarge.mldsa.pub";
const UPDATE: &str = "src/harbor/src/update.rs";

/// The four constants of update.rs.
#[derive(Clone)]
struct Keys {
    ed: String,
    ed_standby: String,
    ml: String,
    ml_standby: String,
}

fn good_keys() -> Keys {
    Keys {
        ed: GOOD.to_string(),
        ed_standby: STANDBY.to_string(),
        ml: mldsa_test_public(&[1; 32]),
        ml_standby: mldsa_test_public(&[2; 32]),
    }
}

/// The two files beside the get scripts; `None` leaves one out.
struct Shipped {
    ed: Option<String>,
    ml: Option<String>,
}

fn shipped_for(keys: &Keys) -> Shipped {
    Shipped {
        ed: Some(pub_file(&keys.ed)),
        ml: Some(format!("{}\n", keys.ml)),
    }
}

fn clean(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(&name);
        }
    }
    command.env("GIT_CONFIG_NOSYSTEM", "1");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = clean("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "xlarge-release-key-{}-{n}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

fn update_source(keys: &Keys) -> String {
    format!(
        "//! The release keys.\n\npub const RELEASE_PUBLIC_KEY: &str = \"{}\";\n\npub const RELEASE_STANDBY_PUBLIC_KEY: &str = \"{}\";\n\npub const RELEASE_MLDSA_PUBLIC_KEY: &str = \"{}\";\n\npub const RELEASE_MLDSA_STANDBY_PUBLIC_KEY: &str = \"{}\";\n",
        keys.ed, keys.ed_standby, keys.ml, keys.ml_standby
    )
}

fn pub_file(key: &str) -> String {
    format!("untrusted comment: minisign public key\n{key}\n")
}

fn repository(root: &Path, keys: &Keys, shipped: &Shipped) -> PathBuf {
    let repo = root.join("source");
    std::fs::create_dir_all(repo.join("src/harbor/src")).expect("source folder");
    std::fs::create_dir_all(repo.join("deploy/get")).expect("get folder");
    std::fs::write(repo.join(UPDATE), update_source(keys)).expect("update.rs");
    if let Some(key) = &shipped.ed {
        std::fs::write(repo.join(KEY_FILE), key).expect("public key");
    }
    if let Some(key) = &shipped.ml {
        std::fs::write(repo.join(MLDSA_FILE), key).expect("ML-DSA public key");
    }
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.name", "Somebody On This Machine"]);
    git(&repo, &["config", "user.email", "somebody@machine.example"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "--no-verify", "-m", "the release"]);
    repo
}

fn check(repo: &Path, args: &[&str]) -> Output {
    clean(BIN)
        .current_dir(repo)
        .args(args)
        .output()
        .expect("the check runs")
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Run the check on a repository made of these keys and files.
fn judged(name: &str, keys: &Keys, shipped: &Shipped) -> (bool, String) {
    let root = scratch(name);
    let repo = repository(&root, keys, shipped);
    let ran = check(&repo, &["--rev", "HEAD"]);
    let out = said(&ran);
    let _ = std::fs::remove_dir_all(&root);
    (ran.status.success(), out)
}

#[test]
fn an_empty_release_key_is_refused() {
    let keys = Keys {
        ed: String::new(),
        ..good_keys()
    };
    let (passed, out) = judged("empty", &keys, &shipped_for(&good_keys()));
    assert!(!passed, "an empty key passed");
    assert!(out.contains("RELEASE_PUBLIC_KEY is empty"), "{out}");
    assert!(out.contains(KEY_FILE), "the public half is named: {out}");
}

#[test]
fn a_malformed_release_key_is_refused() {
    let keys = Keys {
        ed: "not a key".into(),
        ..good_keys()
    };
    let (passed, out) = judged("malformed", &keys, &shipped_for(&good_keys()));
    assert!(!passed, "a malformed key passed");
    assert!(
        out.contains("not a well-formed minisign public key"),
        "{out}"
    );
}

#[test]
fn a_missing_public_key_file_is_refused() {
    let keys = good_keys();
    let shipped = Shipped {
        ed: None,
        ..shipped_for(&keys)
    };
    let (passed, out) = judged("missing", &keys, &shipped);
    assert!(!passed, "a missing .pub passed");
    assert!(out.contains(KEY_FILE), "{out}");
    assert!(out.contains("is not in"), "{out}");
}

#[test]
fn a_public_key_file_with_a_different_key_is_refused() {
    let keys = good_keys();
    let shipped = Shipped {
        ed: Some(pub_file(OTHER)),
        ..shipped_for(&keys)
    };
    let (passed, out) = judged("different", &keys, &shipped);
    assert!(!passed, "a different .pub passed");
    assert!(out.contains("holds a different key"), "{out}");
}

#[test]
fn an_empty_ml_dsa_key_is_refused() {
    let keys = Keys {
        ml: String::new(),
        ..good_keys()
    };
    let (passed, out) = judged("mldsa-empty", &keys, &shipped_for(&good_keys()));
    assert!(!passed, "an empty ML-DSA key passed");
    assert!(out.contains("RELEASE_MLDSA_PUBLIC_KEY is empty"), "{out}");
    assert!(out.contains(MLDSA_FILE), "{out}");
    assert!(out.contains("just release-keygen"), "{out}");
}

#[test]
fn a_malformed_ml_dsa_key_is_refused() {
    // Base64 of the wrong length, and text that is not base64 at all.
    for (name, value) in [("short", "AAAA"), ("text", "not a key")] {
        let keys = Keys {
            ml: value.to_string(),
            ..good_keys()
        };
        let (passed, out) = judged(name, &keys, &shipped_for(&good_keys()));
        assert!(!passed, "a malformed ML-DSA key passed");
        assert!(
            out.contains("RELEASE_MLDSA_PUBLIC_KEY")
                && out.contains("not a well-formed ML-DSA-87 public key"),
            "{out}"
        );
    }
}

#[test]
fn a_different_or_missing_ml_dsa_key_file_is_refused() {
    let keys = good_keys();
    let different = Shipped {
        ml: Some(format!("{}\n", mldsa_test_public(&[3; 32]))),
        ..shipped_for(&keys)
    };
    let (passed, out) = judged("mldsa-different", &keys, &different);
    assert!(!passed, "a different xlarge.mldsa.pub passed");
    assert!(
        out.contains(MLDSA_FILE) && out.contains("holds a different key"),
        "{out}"
    );

    let missing = Shipped {
        ml: None,
        ..shipped_for(&keys)
    };
    let (passed, out) = judged("mldsa-missing", &keys, &missing);
    assert!(!passed, "a missing xlarge.mldsa.pub passed");
    assert!(
        out.contains(MLDSA_FILE) && out.contains("is not in"),
        "{out}"
    );
}

#[test]
fn a_missing_or_repeated_standby_is_refused_on_each_side() {
    let cases = [
        (
            "ed-standby-empty",
            Keys {
                ed_standby: String::new(),
                ..good_keys()
            },
            "RELEASE_STANDBY_PUBLIC_KEY is empty",
        ),
        (
            "ed-standby-same",
            Keys {
                ed_standby: GOOD.into(),
                ..good_keys()
            },
            "RELEASE_STANDBY_PUBLIC_KEY",
        ),
        (
            "ml-standby-empty",
            Keys {
                ml_standby: String::new(),
                ..good_keys()
            },
            "RELEASE_MLDSA_STANDBY_PUBLIC_KEY is empty",
        ),
        (
            "ml-standby-same",
            Keys {
                ml_standby: good_keys().ml,
                ..good_keys()
            },
            "RELEASE_MLDSA_STANDBY_PUBLIC_KEY",
        ),
    ];
    for (name, keys, says) in cases {
        let (passed, out) = judged(name, &keys, &shipped_for(&keys));
        assert!(!passed, "{name} passed");
        assert!(out.contains(says), "{name}: {out}");
    }
}

#[test]
fn four_keys_and_matching_files_pass() {
    let keys = good_keys();
    let (passed, out) = judged("matching", &keys, &shipped_for(&keys));
    assert!(passed, "{out}");
    assert!(out.contains("carries its four release keys"), "{out}");
    assert!(out.contains(KEY_FILE) && out.contains(MLDSA_FILE), "{out}");
}

#[test]
fn the_commit_is_judged_not_the_working_tree() {
    let keys = good_keys();
    let root = scratch("worktree-good");
    let repo = repository(&root, &keys, &shipped_for(&keys));
    let empty = Keys {
        ed: String::new(),
        ml: String::new(),
        ..keys.clone()
    };
    std::fs::write(repo.join(UPDATE), update_source(&empty)).expect("worktree update");
    std::fs::remove_file(repo.join(KEY_FILE)).expect("worktree key");
    std::fs::remove_file(repo.join(MLDSA_FILE)).expect("worktree ML-DSA key");
    let ran = check(&repo, &["--rev", "HEAD"]);
    assert!(
        ran.status.success(),
        "the working tree was judged: {}",
        said(&ran)
    );
    let _ = std::fs::remove_dir_all(&root);

    let root = scratch("worktree-bad");
    let repo = repository(&root, &empty, &Shipped { ed: None, ml: None });
    std::fs::write(repo.join(UPDATE), update_source(&keys)).expect("worktree update");
    std::fs::write(repo.join(KEY_FILE), pub_file(GOOD)).expect("worktree key");
    std::fs::write(repo.join(MLDSA_FILE), format!("{}\n", keys.ml)).expect("worktree key");
    let ran = check(&repo, &["--rev", "HEAD"]);
    assert!(
        !ran.status.success(),
        "the working tree passed for an empty commit"
    );
    let _ = std::fs::remove_dir_all(&root);
}
