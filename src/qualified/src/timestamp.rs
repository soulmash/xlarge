//! A timestamp over a digest (RFC 3161, a fake server in tests).

use std::sync::Mutex;

use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair};
use sha2::{Digest, Sha256};

use crate::cms;

/// Something that returns an RFC 3161 time-stamp token for a digest.
pub trait Timestamp {
    /// Stamp `digest`. A missing account or a silent server fails.
    fn stamp(&self, digest: &[u8; 32]) -> Result<Vec<u8>, &'static str>;

    /// The token is inside the file. A stamp that never reaches here is not a
    /// line on the bill. A stand-in has nothing to record.
    fn note_embedded(&self) {}
}

/// A stand-in timestamp server. It signs a real RFC 3161 token with its own
/// key. That key is not the document key, and it is not the server's.
pub struct FakeTimestamp {
    key: EcdsaKeyPair,
    cert_der: Vec<u8>,
    tokens: Mutex<Vec<[u8; 32]>>,
}

impl FakeTimestamp {
    /// A stand-in whose token is signed by `pkcs8` and carries `cert_der`.
    pub fn with_key(pkcs8: &[u8], cert_der: &[u8]) -> Result<Self, &'static str> {
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8)
            .map_err(|_| "the timestamp key could not be read")?;
        Ok(Self {
            key,
            cert_der: cert_der.to_vec(),
            tokens: Mutex::new(Vec::new()),
        })
    }

    /// Digests this stand-in was asked to stamp, in order.
    pub fn stamped(&self) -> Vec<[u8; 32]> {
        self.tokens.lock().expect("the fake-timestamp lock").clone()
    }
}

impl Timestamp for FakeTimestamp {
    fn stamp(&self, digest: &[u8; 32]) -> Result<Vec<u8>, &'static str> {
        self.tokens
            .lock()
            .expect("the fake-timestamp lock")
            .push(*digest);
        cms::timestamp_token(&self.cert_der, digest, |digest| {
            cms::sign_p256(&self.key, digest)
        })
    }
}

/// A server that never answers.
pub struct SilentTimestamp;

impl Timestamp for SilentTimestamp {
    fn stamp(&self, _digest: &[u8; 32]) -> Result<Vec<u8>, &'static str> {
        Err("neither timestamp provider returned a stamp")
    }
}

/// SHA-256 of the signature value, the imprint a timestamp covers.
pub fn imprint(signature: &[u8]) -> [u8; 32] {
    Sha256::digest(signature).into()
}

/// id-ce-extKeyUsage (2.5.29.37). The value is id-kp-timeStamping only.
#[cfg(test)]
const TIMESTAMPING_EKU: &[u8] = &[
    0x30, 0x0a, 0x06, 0x08, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x08,
];

/// A fixture timestamp certificate. RFC 3161: the extended key usage is
/// critical and names only time stamping.
#[cfg(test)]
pub(crate) fn fixture_certificate(key: &rcgen::KeyPair) -> rcgen::Certificate {
    use rcgen::{CertificateParams, CustomExtension, DnType, KeyUsagePurpose};
    let mut params = CertificateParams::default();
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(DnType::CommonName, "fixture timestamp");
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    let mut eku = CustomExtension::from_oid_content(&[2, 5, 29, 37], TIMESTAMPING_EKU.to_vec());
    eku.set_criticality(true);
    params.custom_extensions.push(eku);
    params.self_signed(key).expect("a timestamp certificate")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcgen::KeyPair;
    use x509_parser::certificate::X509Certificate;
    use x509_parser::prelude::FromDer;

    #[test]
    fn the_timestamp_fixture_certificate_has_the_timestamping_eku() {
        let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("a key");
        let cert = fixture_certificate(&key);
        let (_, parsed) = X509Certificate::from_der(cert.der()).expect("the certificate parses");
        let eku = parsed
            .extended_key_usage()
            .expect("the extension parses")
            .expect("the timestamp certificate has an extended key usage");
        assert!(
            eku.critical,
            "time stamping is a critical extended key usage"
        );
        assert!(eku.value.time_stamping);
        assert!(!eku.value.server_auth);
        assert!(!eku.value.client_auth);
        let ts = FakeTimestamp::with_key(key.serialized_der(), cert.der()).expect("a server");
        let token = ts.stamp(&[9u8; 32]).expect("a token");
        assert!(
            token
                .windows(cert.der().len())
                .any(|window| window == cert.der().as_ref()),
            "the token carries the timestamp certificate"
        );
    }

    #[test]
    fn a_fake_stamp_is_an_rfc3161_token_and_not_a_key() {
        let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("a key");
        let cert = fixture_certificate(&key);
        let ts = FakeTimestamp::with_key(key.serialized_der(), cert.der()).expect("a server");
        let digest = [7u8; 32];
        let token = ts.stamp(&digest).expect("a token");
        assert_eq!(token.first().copied(), Some(0x30));
        assert!(token.windows(digest.len()).any(|window| window == digest));
        assert!(
            !token
                .windows(key.serialized_der().len())
                .any(|window| window == key.serialized_der())
        );
        assert_eq!(ts.stamped(), vec![digest]);
    }

    #[test]
    fn a_silent_server_returns_no_token() {
        assert!(SilentTimestamp.stamp(&[1u8; 32]).is_err());
    }
}
