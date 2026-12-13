//! Spec 234's acceptance, side by side. Every key here is made in the test
//! from fixed bytes; no product key is used.

use super::*;
use crate::fake::{MLDSA_TEST_SEED, mldsa_test_public, mldsa_test_sign, release_keys};
use crate::update::{sign, sign_with};
use aws_lc_rs::signature::{KeyPair, ML_DSA_44_SIGNING, ML_DSA_65_SIGNING, PqdsaKeyPair};

const CONTENT: &[u8] = b"{\"version\":\"0.2.0\"}\n";
const OTHER_SEED: [u8; 32] = [3u8; 32];
const STANDBY_SEED: [u8; 32] = [5u8; 32];

fn both(content: &[u8]) -> Signatures {
    Signatures {
        ed25519: Some(sign(content).1),
        mldsa: Some(mldsa_test_sign(&MLDSA_TEST_SEED, content)),
    }
}

fn refusal(content: &[u8], signatures: &Signatures, keys: &ReleaseKeys) -> String {
    match verify_release(content, signatures, keys) {
        Err(Error::Signature(why)) => why,
        other => panic!("refused as a signature, not {other:?}"),
    }
}

const ED: &str = "Ed25519 (.sig)";
const ML: &str = "ML-DSA-87 (.mldsa)";

#[test]
fn both_signatures_good_verify() {
    verify_release(CONTENT, &both(CONTENT), &release_keys()).expect("both hold");
}

#[test]
fn a_missing_signature_is_refused_by_name_on_each_side() {
    let mut no_sig = both(CONTENT);
    no_sig.ed25519 = None;
    let why = refusal(CONTENT, &no_sig, &release_keys());
    assert!(
        why.contains(&format!("{ED}: the signature file is missing")),
        "{why}"
    );
    assert!(!why.contains(ML), "only the missing side is named: {why}");

    let mut no_mldsa = both(CONTENT);
    no_mldsa.mldsa = None;
    let why = refusal(CONTENT, &no_mldsa, &release_keys());
    assert!(
        why.contains(&format!("{ML}: the signature file is missing")),
        "{why}"
    );
    assert!(!why.contains(ED), "only the missing side is named: {why}");
}

#[test]
fn a_wrong_signature_is_refused_on_each_side() {
    let other = both(b"another file");
    let mut wrong_sig = both(CONTENT);
    wrong_sig.ed25519 = other.ed25519.clone();
    let why = refusal(CONTENT, &wrong_sig, &release_keys());
    assert!(why.contains(ED) && !why.contains(ML), "{why}");

    let mut wrong_mldsa = both(CONTENT);
    wrong_mldsa.mldsa = other.mldsa.clone();
    let why = refusal(CONTENT, &wrong_mldsa, &release_keys());
    assert!(why.contains(ML) && !why.contains(ED), "{why}");
    assert!(why.contains("does not match the file"), "{why}");
}

#[test]
fn one_changed_byte_is_refused_and_both_sides_are_named() {
    let signatures = both(CONTENT);
    let mut changed = CONTENT.to_vec();
    changed[3] ^= 1;
    let why = refusal(&changed, &signatures, &release_keys());
    assert!(why.contains(ED), "{why}");
    assert!(why.contains(ML), "{why}");
}

#[test]
fn swapped_signature_files_are_refused() {
    let good = both(CONTENT);
    let swapped = Signatures {
        ed25519: good.mldsa.clone(),
        mldsa: good.ed25519.clone(),
    };
    let why = refusal(CONTENT, &swapped, &release_keys());
    assert!(
        why.contains(&format!("{ED}: it is not a Minisign signature")),
        "{why}"
    );
    assert!(
        why.contains(&format!("{ML}: it is not an ML-DSA signature file")),
        "{why}"
    );

    // Only one side swapped in: the .sig text in both places, then the .mldsa.
    let sig_twice = Signatures {
        ed25519: good.ed25519.clone(),
        mldsa: good.ed25519.clone(),
    };
    assert!(refusal(CONTENT, &sig_twice, &release_keys()).contains(ML));
    let mldsa_twice = Signatures {
        ed25519: good.mldsa.clone(),
        mldsa: good.mldsa.clone(),
    };
    assert!(refusal(CONTENT, &mldsa_twice, &release_keys()).contains(ED));

    // release.json's .mldsa beside xlarge: a good signature of another artefact.
    let manifest = b"{\"version\":\"0.2.0\",\"images\":{}}\n";
    let binary = b"\x7fELF the xlarge binary";
    let mut moved = both(binary);
    moved.mldsa = both(manifest).mldsa;
    let why = refusal(binary, &moved, &release_keys());
    assert!(why.contains(ML) && !why.contains(ED), "{why}");
}

#[test]
fn a_key_the_binary_does_not_carry_is_refused_on_each_side() {
    let mut foreign_ed = both(CONTENT);
    foreign_ed.ed25519 = Some(sign_with(&OTHER_SEED, &[9; 8], CONTENT).1);
    let why = refusal(CONTENT, &foreign_ed, &release_keys());
    assert!(why.contains(ED) && !why.contains(ML), "{why}");
    assert!(why.contains("does not carry"), "{why}");

    let mut foreign_ml = both(CONTENT);
    foreign_ml.mldsa = Some(mldsa_test_sign(&OTHER_SEED, CONTENT));
    let why = refusal(CONTENT, &foreign_ml, &release_keys());
    assert!(why.contains(ML) && !why.contains(ED), "{why}");
    assert!(why.contains("does not carry"), "{why}");
}

/// A valid ML-DSA-44 or ML-DSA-65 signature, with its key's id, is refused by
/// its header alone, even when that weaker key were somehow carried.
#[test]
fn a_lower_ml_dsa_level_is_refused_by_its_header() {
    for (algorithm, level) in [
        ("ML-DSA-44", &ML_DSA_44_SIGNING),
        ("ML-DSA-65", &ML_DSA_65_SIGNING),
    ] {
        let pair = PqdsaKeyPair::from_seed(level, &OTHER_SEED).expect("a test key");
        let mut signature = vec![0u8; level.signature_len()];
        let length = pair.sign(CONTENT, &mut signature).expect("signed");
        signature.truncate(length);
        let id = mldsa_key_id(pair.public_key().as_ref());
        let mut keys = release_keys();
        keys.mldsa.push(STANDARD.encode(pair.public_key().as_ref()));
        let signatures = Signatures {
            ed25519: Some(sign(CONTENT).1),
            mldsa: Some(render_mldsa(algorithm, &id, &signature)),
        };
        let why = refusal(CONTENT, &signatures, &keys);
        assert!(
            why.contains(&format!(
                "{ML}: it is signed with {algorithm}, and this binary requires ML-DSA-87"
            )),
            "{why}"
        );
    }
}

#[test]
fn the_standby_key_verifies_on_either_side_and_a_third_key_does_not() {
    let (standby_ed, _) = sign_with(&STANDBY_SEED, &[7; 8], b"");
    let keys = ReleaseKeys {
        ed25519: vec![release_keys().ed25519[0].clone(), standby_ed],
        mldsa: vec![
            mldsa_test_public(&MLDSA_TEST_SEED),
            mldsa_test_public(&STANDBY_SEED),
        ],
    };

    let by_standby_ed = Signatures {
        ed25519: Some(sign_with(&STANDBY_SEED, &[7; 8], CONTENT).1),
        mldsa: Some(mldsa_test_sign(&MLDSA_TEST_SEED, CONTENT)),
    };
    verify_release(CONTENT, &by_standby_ed, &keys).expect("the Ed25519 standby holds");

    let by_standby_ml = Signatures {
        ed25519: Some(sign(CONTENT).1),
        mldsa: Some(mldsa_test_sign(&STANDBY_SEED, CONTENT)),
    };
    verify_release(CONTENT, &by_standby_ml, &keys).expect("the ML-DSA standby holds");

    let by_neither = Signatures {
        ed25519: Some(sign_with(&OTHER_SEED, &[9; 8], CONTENT).1),
        mldsa: Some(mldsa_test_sign(&OTHER_SEED, CONTENT)),
    };
    let why = refusal(CONTENT, &by_neither, &keys);
    assert!(why.contains(ED) && why.contains(ML), "{why}");
}

#[test]
fn a_build_with_no_key_on_a_side_verifies_nothing() {
    let mut keys = release_keys();
    keys.mldsa.clear();
    assert!(keys.is_empty());
    let why = refusal(CONTENT, &both(CONTENT), &keys);
    assert!(why.contains("this build carries no ML-DSA-87 key"), "{why}");
    assert!(ReleaseKeys::new(["", " "], [""]).is_empty());
    assert!(!release_keys().is_empty());
}

#[test]
fn the_mldsa_file_is_read_strictly() {
    let good = mldsa_test_sign(&MLDSA_TEST_SEED, CONTENT);
    MldsaSignature::parse(&good).expect("the file as written");
    let lines: Vec<&str> = good.lines().collect();
    let joined = |lines: &[&str]| lines.join("\n") + "\n";

    let reordered = joined(&[lines[0], lines[2], lines[1], lines[3]]);
    assert!(MldsaSignature::parse(&reordered).is_err(), "wrong order");
    let unknown = joined(&[lines[0], lines[1], "comment: hello", lines[3]]);
    assert!(MldsaSignature::parse(&unknown).is_err(), "an unknown line");
    let twice = joined(&[lines[0], lines[1], lines[2], lines[3], lines[3]]);
    let why = MldsaSignature::parse(&twice).expect_err("a second signature");
    assert!(why.contains("exactly four"), "{why}");
    let upper = joined(&[
        lines[0],
        lines[1],
        &lines[2].to_uppercase().replace("KEY:", "key:"),
        lines[3],
    ]);
    assert!(
        MldsaSignature::parse(&upper).is_err(),
        "the id is lowercase hex"
    );
    let short = joined(&[lines[0], lines[1], lines[2], "signature: AAAA"]);
    assert!(MldsaSignature::parse(&short).is_err(), "a short signature");
    assert!(MldsaSignature::parse("").is_err());
}

#[test]
fn the_key_id_and_the_openssl_prefix_are_what_the_spec_says() {
    let pair = crate::fake::mldsa_test_pair(&MLDSA_TEST_SEED);
    let raw = pair.public_key().as_ref().to_vec();
    assert_eq!(raw.len(), MLDSA_PUBLIC_KEY_LEN);
    let id = mldsa_key_id(&raw);
    assert_eq!(id.len(), 16);
    assert_eq!(id, hex::encode(&Sha256::digest(&raw)[..8]));
    let signature =
        MldsaSignature::parse(&mldsa_test_sign(&MLDSA_TEST_SEED, CONTENT)).expect("read");
    assert_eq!(signature.key_id, id);
    assert_eq!(signature.signature.len(), MLDSA_SIGNATURE_LEN);

    // The hand check in docs/installer.md prefixes the raw key with this DER.
    use aws_lc_rs::encoding::AsDer;
    let der = pair.public_key().as_der().expect("der");
    let mut built = STANDARD.decode(MLDSA_SPKI_PREFIX_BASE64).expect("base64");
    built.extend_from_slice(&raw);
    assert_eq!(der.as_ref(), built.as_slice());
}

#[test]
fn a_malformed_carried_key_is_refused() {
    assert!(parse_mldsa_key("not base64!").is_err());
    assert!(parse_mldsa_key("AAAA").is_err());
    parse_mldsa_key(&mldsa_test_public(&MLDSA_TEST_SEED)).expect("a real key");
    assert!(parse_ed25519_key("not a key").is_err());
}

#[test]
fn files_beside_an_artefact_are_verified_the_way_an_update_will() {
    let folder = std::env::temp_dir().join(format!(
        "harbor-signature-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("temp folder");
    let artefact = folder.join("xlarge");
    std::fs::write(&artefact, CONTENT).expect("artefact");
    let keys = crate::update::sign_beside(&artefact, CONTENT);
    verify_release_file(&artefact, &keys).expect("verified");
    assert!(folder.join("xlarge.sig").exists());
    assert!(folder.join("xlarge.mldsa").exists());
    std::fs::write(&artefact, b"tent").expect("changed");
    assert!(verify_release_file(&artefact, &keys).is_err());
    std::fs::remove_dir_all(&folder).ok();
}
