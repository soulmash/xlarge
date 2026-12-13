//! Certificates for the walk. The private keys stay in this process, on the
//! signer stand-in. Nothing here is written into a workspace: the national id
//! is minted into the certificate, and the walk names the signer itself.

use rcgen::{
    BasicConstraints, CertificateParams, CertifiedIssuer, CustomExtension, DnType, IsCa, KeyPair,
    KeyUsagePurpose,
};

use xlarge_qualified::{Revocation, Revoked};

/// The national id the named fixture certificate carries. Not a database seed.
pub(crate) const NAMED: &str = "10000000146";
/// A different national id, so the wrong person is refused.
pub(crate) const OTHER: &str = "10000000147";

const QC_STATEMENTS: &[u64] = &[1, 3, 6, 1, 5, 5, 7, 1, 3];
const QC_STATEMENTS_DER: &[u8] = &[
    0x30, 0x0a, 0x30, 0x08, 0x06, 0x06, 0x04, 0x00, 0x8e, 0x46, 0x01, 0x01,
];
const SERIAL_NUMBER: &[u64] = &[2, 5, 4, 5];
const TIMESTAMPING_EKU: &[u8] = &[
    0x30, 0x0a, 0x06, 0x08, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x08,
];

/// How the walk answers revocation for one certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// OCSP says the certificate is good.
    Good,
    /// OCSP says the certificate is revoked.
    Revoked,
    /// Neither OCSP nor the CRL answers.
    Unchecked,
}

/// One card the walk helper holds. The key does not leave this struct.
pub(crate) struct CardMaterial {
    pub code: &'static str,
    pub cert: Vec<u8>,
    pub(crate) pkcs8: Vec<u8>,
    pub mode: Mode,
}

/// The roots and cards minted for one process.
pub(crate) struct Minted {
    pub root: Vec<u8>,
    pub cards: Vec<CardMaterial>,
}

/// What may be said about the fixture. The key and the PIN are not in it.
#[cfg(test)]
pub(crate) fn public_note(minted: &Minted) -> String {
    let mut note = String::from("fixture cards");
    for card in &minted.cards {
        note.push(' ');
        note.push_str(card.code);
    }
    note
}

/// Mint the root we treat as on the list, and one card for each refusal.
pub(crate) fn mint() -> Result<Minted, &'static str> {
    let root_key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)
        .map_err(|_| "the fixture root could not be made")?;
    let mut ca = CertificateParams::default();
    ca.distinguished_name = rcgen::DistinguishedName::new();
    ca.distinguished_name
        .push(DnType::CommonName, "fixture BTK root");
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let issuer = CertifiedIssuer::self_signed(ca, root_key).map_err(|_| "the fixture root")?;
    let root = issuer.der().to_vec();

    let other_key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)
        .map_err(|_| "the other root could not be made")?;
    let mut other_ca = CertificateParams::default();
    other_ca.distinguished_name = rcgen::DistinguishedName::new();
    other_ca
        .distinguished_name
        .push(DnType::CommonName, "fixture other root");
    other_ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    other_ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let other_issuer =
        CertifiedIssuer::self_signed(other_ca, other_key).map_err(|_| "the other root")?;

    let good = leaf(&issuer, "good", NAMED, true)?;
    let revoked = leaf(&issuer, "revoked", NAMED, true)?;
    let other = leaf(&issuer, "other", OTHER, true)?;
    let unchecked = leaf(&issuer, "unchecked", NAMED, true)?;
    let plain = leaf(&issuer, "plain", NAMED, false)?;
    let unlisted = leaf(&other_issuer, "unlisted", NAMED, true)?;
    // The root keys die with the issuers. Only the treated root's certificate stays.
    Ok(Minted {
        root,
        cards: vec![
            with_mode(good, Mode::Good),
            with_mode(revoked, Mode::Revoked),
            with_mode(other, Mode::Good),
            with_mode(unchecked, Mode::Unchecked),
            with_mode(plain, Mode::Good),
            with_mode(unlisted, Mode::Good),
        ],
    })
}

fn with_mode(card: (Vec<u8>, Vec<u8>, &'static str), mode: Mode) -> CardMaterial {
    CardMaterial {
        code: card.2,
        cert: card.0,
        pkcs8: card.1,
        mode,
    }
}

fn leaf(
    issuer: &CertifiedIssuer<'_, impl rcgen::SigningKey>,
    code: &'static str,
    national_id: &str,
    qualified: bool,
) -> Result<(Vec<u8>, Vec<u8>, &'static str), &'static str> {
    let mut params = CertificateParams::default();
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(DnType::CommonName, "fixture signer");
    params
        .distinguished_name
        .push(DnType::CustomDnType(SERIAL_NUMBER.to_vec()), national_id);
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    if qualified {
        params
            .custom_extensions
            .push(CustomExtension::from_oid_content(
                QC_STATEMENTS,
                QC_STATEMENTS_DER.to_vec(),
            ));
    }
    let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)
        .map_err(|_| "the fixture card could not be made")?;
    let cert = params
        .signed_by(&key, issuer)
        .map_err(|_| "the fixture certificate could not be signed")?
        .der()
        .to_vec();
    Ok((cert, key.serialize_der(), code))
}

/// A timestamp certificate. The extended key usage is critical and names only
/// time stamping.
pub(crate) fn timestamp_certificate(key: &KeyPair) -> Result<rcgen::Certificate, &'static str> {
    let mut params = CertificateParams::default();
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(DnType::CommonName, "fixture timestamp");
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    let mut eku = CustomExtension::from_oid_content(&[2, 5, 29, 37], TIMESTAMPING_EKU.to_vec());
    eku.set_criticality(true);
    params.custom_extensions.push(eku);
    params
        .self_signed(key)
        .map_err(|_| "the timestamp certificate could not be made")
}

/// The revocation answer for one pairing, the same bytes every time it is asked.
pub(crate) struct StandIn {
    mode: Mode,
    ocsp: Vec<u8>,
}

pub(crate) fn stand_in(mode: Mode) -> StandIn {
    StandIn {
        mode,
        ocsp: ocsp_fixture(),
    }
}

impl Revocation for StandIn {
    fn ocsp(&self, _cert_der: &[u8]) -> Option<Revoked> {
        match self.mode {
            Mode::Good => Some(Revoked::Good),
            Mode::Revoked => Some(Revoked::Revoked),
            Mode::Unchecked => None,
        }
    }

    fn crl(&self, _cert_der: &[u8]) -> Option<Revoked> {
        None
    }

    fn ocsp_bytes(&self, _cert_der: &[u8]) -> Option<Vec<u8>> {
        match self.mode {
            Mode::Unchecked => None,
            Mode::Good | Mode::Revoked => Some(self.ocsp.clone()),
        }
    }
}

/// A successful OCSPResponse whose basic response is a marker. The same bytes
/// the qualified crate embeds, so the signature is deterministic.
fn ocsp_fixture() -> Vec<u8> {
    let oid = [
        0x06, 0x09, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01, 0x01,
    ];
    let marker = b"fixture-ocsp";
    let octet = tlv(0x04, marker);
    let response = tlv(0x30, &join(&[&oid, &octet]));
    let explicit = tlv(0xa0, &response);
    let status = tlv(0x0a, &[0x00]);
    tlv(0x30, &join(&[&status, &explicit]))
}

fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(tag);
    out.push(body.len() as u8);
    out.extend_from_slice(body);
    out
}

fn join(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in parts {
        out.extend_from_slice(part);
    }
    out
}
