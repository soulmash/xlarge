//! A detached CAdES signature and the RFC 3161 token inside it (spec 159).
//!
//! The card signs the digest of the signed attributes. That digest commits to
//! the PDF byte-range digest. The private key is not an argument of anything
//! here: the caller passes a closure that signs one digest.

use sha2::{Digest, Sha256};
use x509_parser::certificate::X509Certificate;
use x509_parser::prelude::FromDer;

use crate::pades;

const OID_SHA256: &[u8] = &[
    0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01,
];
const OID_ECDSA_SHA256: &[u8] = &[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
const OID_SIGNED_DATA: &[u8] = &[
    0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02,
];
const OID_DATA: &[u8] = &[
    0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x01,
];
const OID_TST_INFO: &[u8] = &[
    0x06, 0x0b, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x01, 0x04,
];
const OID_CONTENT_TYPE: &[u8] = &[
    0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x03,
];
const OID_MESSAGE_DIGEST: &[u8] = &[
    0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04,
];
const OID_SIGNING_CERT_V2: &[u8] = &[
    0x06, 0x0b, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x2f,
];
const OID_SIGNATURE_TIMESTAMP: &[u8] = &[
    0x06, 0x0b, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x0e,
];
/// Fixture policy 1.2.3.4.1. Not a qualified timestamp policy.
const OID_POLICY: &[u8] = &[0x06, 0x04, 0x2a, 0x03, 0x04, 0x01];

/// What a signed PDF carries, once the CMS and the timestamp both verify.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedPdf {
    /// SHA-256 of the bytes outside `/Contents`.
    pub byte_range: [u8; 32],
    /// SHA-256 of the CMS signature value. The timestamp's imprint is this.
    pub signature_imprint: [u8; 32],
}

/// The digest the card signs: the signed attributes over `message_digest`.
///
/// The browser asks the card for this, then the same attributes are embedded.
/// One function builds both, so the card and the file cannot disagree.
pub fn signing_digest(leaf: &[u8], message_digest: &[u8; 32]) -> Result<[u8; 32], &'static str> {
    Ok(attributes(leaf, message_digest)?.1)
}

fn attributes(leaf: &[u8], message_digest: &[u8; 32]) -> Result<(Vec<u8>, [u8; 32]), &'static str> {
    let (issuer, serial) = issuer_and_serial(leaf)?;
    let attrs = signed_attribute_set(&[
        attribute(OID_CONTENT_TYPE, OID_DATA),
        attribute(OID_MESSAGE_DIGEST, &octet(message_digest)),
        attribute(
            OID_SIGNING_CERT_V2,
            &signing_cert_v2(leaf, &issuer, &serial),
        ),
    ]);
    let digest = sha256(&attrs);
    Ok((attrs, digest))
}

/// Build a detached CAdES signature over `message_digest`, with one RFC 3161
/// token over the signature value. `sign` and `stamp` each see a digest.
pub(crate) fn detached<S, T>(
    leaf: &[u8],
    chain: &[&[u8]],
    message_digest: &[u8; 32],
    sign: S,
    stamp: T,
) -> Result<Vec<u8>, &'static str>
where
    S: FnOnce(&[u8; 32]) -> Result<Vec<u8>, &'static str>,
    T: FnOnce(&[u8; 32]) -> Result<Vec<u8>, &'static str>,
{
    let (issuer, serial) = issuer_and_serial(leaf)?;
    let (attrs, digest) = attributes(leaf, message_digest)?;
    let signature = sign(&digest)?;
    let imprint = sha256(&signature);
    let token = stamp(&imprint)?;
    let unsigned = signed_attribute_set(&[attribute(OID_SIGNATURE_TIMESTAMP, &token)]);
    let info = signer_info(&issuer, &serial, &attrs, &signature, Some(&unsigned));
    let mut certs = vec![leaf];
    certs.extend_from_slice(chain);
    Ok(content_info(&certs, &info, OID_DATA, None))
}

/// An RFC 3161 time-stamp token whose imprint is `imprint`.
pub(crate) fn timestamp_token<S>(
    cert_der: &[u8],
    imprint: &[u8; 32],
    sign: S,
) -> Result<Vec<u8>, &'static str>
where
    S: FnOnce(&[u8; 32]) -> Result<Vec<u8>, &'static str>,
{
    let tst = tst_info(imprint);
    let (issuer, serial) = issuer_and_serial(cert_der)?;
    let attrs = signed_attribute_set(&[
        attribute(OID_CONTENT_TYPE, OID_TST_INFO),
        attribute(OID_MESSAGE_DIGEST, &octet(&sha256(&tst))),
    ]);
    let signature = sign(&sha256(&attrs))?;
    let info = signer_info(&issuer, &serial, &attrs, &signature, None);
    Ok(content_info(&[cert_der], &info, OID_TST_INFO, Some(&tst)))
}

/// The embedded CMS verifies, the byte range matches its message digest, and
/// the embedded timestamp covers the signature value.
pub fn check_signed_pdf(pdf: &[u8]) -> Result<SignedPdf, &'static str> {
    let byte_range = pades::byte_range_digest(pdf)?;
    let (start, end) = pades::contents_hex(pdf)?;
    let bytes = hex::decode(&pdf[start..end]).map_err(|_| "the signature contents are not hex")?;
    let cms = der_value(&bytes).ok_or("the signature contents are not a cms")?;
    let signed = cms_over(cms, &byte_range)?;
    Ok(SignedPdf {
        byte_range,
        signature_imprint: signed,
    })
}

/// Sign one SHA-256 digest with a P-256 key. The key stays with the caller.
pub(crate) fn sign_p256(
    key: &aws_lc_rs::signature::EcdsaKeyPair,
    digest: &[u8; 32],
) -> Result<Vec<u8>, &'static str> {
    let imported = aws_lc_rs::digest::Digest::import_less_safe(digest, &aws_lc_rs::digest::SHA256)
        .map_err(|_| "the card could not sign")?;
    let signature = key
        .sign_digest(&imported)
        .map_err(|_| "the card could not sign")?;
    Ok(signature.as_ref().to_vec())
}

fn cms_over(cms: &[u8], message: &[u8; 32]) -> Result<[u8; 32], &'static str> {
    let parts = parse_signed(cms)?;
    if attribute_value(parts.signed_body, OID_CONTENT_TYPE) != Some(OID_DATA) {
        return Err("the signature content type is not data");
    }
    let digest_found = octet_of(
        attribute_value(parts.signed_body, OID_MESSAGE_DIGEST)
            .ok_or("the signature has no message digest")?,
    )
    .ok_or("the message digest is not 32 bytes")?;
    if digest_found != *message {
        return Err("the byte range does not match the signature");
    }
    let cert = matching_cert(&parts.certs, parts.issuer, parts.serial)
        .ok_or("the signer certificate is not in the signature")?;
    verify_p256(
        cert,
        &sha256(&retag(parts.signed_tlv, 0x31)),
        parts.signature,
    )?;
    let unsigned = parts.unsigned_body.ok_or("the file has no timestamp")?;
    let token =
        attribute_value(unsigned, OID_SIGNATURE_TIMESTAMP).ok_or("the file has no timestamp")?;
    let token_parts = parse_signed(token)?;
    if attribute_value(token_parts.signed_body, OID_CONTENT_TYPE) != Some(OID_TST_INFO) {
        return Err("the timestamp is not an rfc 3161 token");
    }
    let tst = token_parts
        .econtent
        .ok_or("the timestamp has no tst info")?;
    let imprint = tst_imprint(tst).ok_or("the timestamp imprint is missing")?;
    let signature_imprint = sha256(parts.signature);
    if imprint != signature_imprint {
        return Err("the timestamp does not cover the signature");
    }
    let tst_digest = sha256(tst);
    let stamped = octet_of(
        attribute_value(token_parts.signed_body, OID_MESSAGE_DIGEST)
            .ok_or("the timestamp has no message digest")?,
    )
    .ok_or("the timestamp digest is not 32 bytes")?;
    if stamped != tst_digest {
        return Err("the timestamp signature does not cover its token");
    }
    let tsa = matching_cert(&token_parts.certs, token_parts.issuer, token_parts.serial)
        .ok_or("the timestamp certificate is not in the token")?;
    verify_p256(
        tsa,
        &sha256(&retag(token_parts.signed_tlv, 0x31)),
        token_parts.signature,
    )?;
    Ok(signature_imprint)
}

fn verify_p256(cert_der: &[u8], digest: &[u8; 32], signature: &[u8]) -> Result<(), &'static str> {
    let (_, cert) =
        X509Certificate::from_der(cert_der).map_err(|_| "the certificate is not der")?;
    let spki = cert.public_key().raw;
    let imported = aws_lc_rs::digest::Digest::import_less_safe(digest, &aws_lc_rs::digest::SHA256)
        .map_err(|_| "the signature does not verify")?;
    aws_lc_rs::signature::UnparsedPublicKey::new(
        &aws_lc_rs::signature::ECDSA_P256_SHA256_ASN1,
        spki,
    )
    .verify_digest(&imported, signature)
    .map_err(|_| "the signature does not verify")
}

fn issuer_and_serial(cert_der: &[u8]) -> Result<(Vec<u8>, Vec<u8>), &'static str> {
    let (_, cert) =
        X509Certificate::from_der(cert_der).map_err(|_| "the certificate is not der")?;
    let serial = cert.raw_serial();
    if serial.is_empty() {
        return Err("the certificate has no serial");
    }
    Ok((cert.issuer().as_raw().to_vec(), serial.to_vec()))
}

fn signing_cert_v2(cert_der: &[u8], issuer: &[u8], serial: &[u8]) -> Vec<u8> {
    let cert_hash = octet(&sha256(cert_der));
    let directory = tlv(0xa4, issuer);
    let names = tlv(0x30, &directory);
    let issuer_serial = tlv(0x30, &join(&[&names, &tlv(0x02, serial)]));
    let ess = tlv(0x30, &join(&[&cert_hash, &issuer_serial]));
    tlv(0x30, &ess)
}

fn tst_info(imprint: &[u8; 32]) -> Vec<u8> {
    let hashed = octet(imprint);
    let message = tlv(0x30, &join(&[&alg_sha256(), &hashed]));
    tlv(
        0x30,
        &join(&[
            &tlv(0x02, &[0x01]),
            OID_POLICY,
            &message,
            &tlv(0x02, &[0x01]),
            &tlv(0x18, b"20261030000000Z"),
        ]),
    )
}

fn content_info(
    certs: &[&[u8]],
    signer: &[u8],
    content_type: &[u8],
    econtent: Option<&[u8]>,
) -> Vec<u8> {
    // RFC 5652: version 1 when every certificate is a PKI certificate and
    // every SignerInfo uses issuerAndSerialNumber.
    let version = tlv(0x02, &[0x01]);
    let algs = tlv(0x31, &alg_sha256());
    let encap = match econtent {
        None => tlv(0x30, content_type),
        Some(bytes) => {
            let explicit = tlv(0xa0, &octet(bytes));
            tlv(0x30, &join(&[content_type, &explicit]))
        }
    };
    let cert_set = implicit_set(0xa0, certs);
    let infos = tlv(0x31, signer);
    let signed = tlv(0x30, &join(&[&version, &algs, &encap, &cert_set, &infos]));
    tlv(0x30, &join(&[OID_SIGNED_DATA, &tlv(0xa0, &signed)]))
}

fn signer_info(
    issuer: &[u8],
    serial: &[u8],
    signed_set: &[u8],
    signature: &[u8],
    unsigned_set: Option<&[u8]>,
) -> Vec<u8> {
    let sid = tlv(0x30, &join(&[issuer, &tlv(0x02, serial)]));
    let mut body = join(&[
        &tlv(0x02, &[0x01]),
        &sid,
        &alg_sha256(),
        &retag(signed_set, 0xa0),
        &alg_ecdsa(),
        &octet(signature),
    ]);
    if let Some(unsigned) = unsigned_set {
        body.extend(retag(unsigned, 0xa1));
    }
    tlv(0x30, &body)
}

fn attribute(oid: &[u8], value: &[u8]) -> Vec<u8> {
    tlv(0x30, &join(&[oid, &tlv(0x31, value)]))
}

fn signed_attribute_set(attrs: &[Vec<u8>]) -> Vec<u8> {
    let mut attrs = attrs.to_vec();
    attrs.sort();
    let mut body = Vec::new();
    for attr in &attrs {
        body.extend_from_slice(attr);
    }
    tlv(0x31, &body)
}

fn alg_sha256() -> Vec<u8> {
    tlv(0x30, &join(&[OID_SHA256, &[0x05, 0x00]]))
}

fn alg_ecdsa() -> Vec<u8> {
    tlv(0x30, OID_ECDSA_SHA256)
}

fn implicit_set(tag: u8, values: &[&[u8]]) -> Vec<u8> {
    let mut values: Vec<&[u8]> = values.to_vec();
    values.sort_unstable();
    let mut body = Vec::new();
    for value in values {
        body.extend_from_slice(value);
    }
    retag(&tlv(0x31, &body), tag)
}

fn octet(bytes: &[u8]) -> Vec<u8> {
    tlv(0x04, bytes)
}

fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 4);
    out.push(tag);
    push_len(&mut out, body.len());
    out.extend_from_slice(body);
    out
}

fn push_len(out: &mut Vec<u8>, len: usize) {
    if len < 128 {
        out.push(len as u8);
    } else if len < 256 {
        out.push(0x81);
        out.push(len as u8);
    } else if len < 65_536 {
        out.push(0x82);
        out.push((len >> 8) as u8);
        out.push((len & 0xff) as u8);
    } else {
        out.push(0x83);
        out.push((len >> 16) as u8);
        out.push((len >> 8) as u8);
        out.push((len & 0xff) as u8);
    }
}

fn retag(tlv_bytes: &[u8], tag: u8) -> Vec<u8> {
    let mut out = tlv_bytes.to_vec();
    if let Some(first) = out.first_mut() {
        *first = tag;
    }
    out
}

fn join(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in parts {
        out.extend_from_slice(part);
    }
    out
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

struct Parts<'a> {
    certs: Vec<&'a [u8]>,
    issuer: &'a [u8],
    serial: &'a [u8],
    signed_tlv: &'a [u8],
    signed_body: &'a [u8],
    signature: &'a [u8],
    unsigned_body: Option<&'a [u8]>,
    econtent: Option<&'a [u8]>,
}

fn parse_signed(cms: &[u8]) -> Result<Parts<'_>, &'static str> {
    let mut reader = Reader::new(cms);
    let (tag, body) = reader.tlv().ok_or("the cms is not a sequence")?;
    if tag != 0x30 {
        return Err("the cms is not a sequence");
    }
    let mut top = Reader::new(body);
    let (tag, oid) = top.tlv_full().ok_or("the cms has no content type")?;
    if tag != 0x06 || oid != OID_SIGNED_DATA {
        return Err("the cms is not signed data");
    }
    let (tag, explicit) = top.tlv().ok_or("the cms has no signed data")?;
    if tag != 0xa0 {
        return Err("the cms has no signed data");
    }
    let mut signed = Reader::new(explicit);
    let (tag, signed_body) = signed.tlv().ok_or("the signed data is broken")?;
    if tag != 0x30 {
        return Err("the signed data is broken");
    }
    let mut fields = Reader::new(signed_body);
    fields.tlv().ok_or("the signed data is short")?;
    fields.tlv().ok_or("the signed data is short")?;
    let (tag, encap) = fields.tlv().ok_or("the signed data has no content")?;
    if tag != 0x30 {
        return Err("the signed data has no content");
    }
    let econtent = econtent_octets(encap);
    let mut certs = Vec::new();
    let infos = loop {
        let (tag, field, _) = fields.tlv_span().ok_or("the signed data has no signer")?;
        if tag == 0xa0 {
            certs = sequences(field).ok_or("the certificates are broken")?;
        } else if tag == 0xa1 {
            // Revocation info is not part of this signature.
        } else if tag == 0x31 {
            break field;
        } else {
            return Err("the signed data has no signer");
        }
    };
    let mut infos = Reader::new(infos);
    let (tag, info) = infos.tlv().ok_or("the signer info is broken")?;
    if tag != 0x30 {
        return Err("the signer info is broken");
    }
    parse_signer_info(info, certs, econtent)
}

fn parse_signer_info<'a>(
    info: &'a [u8],
    certs: Vec<&'a [u8]>,
    econtent: Option<&'a [u8]>,
) -> Result<Parts<'a>, &'static str> {
    let mut fields = Reader::new(info);
    fields.tlv().ok_or("the signer info is short")?;
    let (tag, sid) = fields.tlv().ok_or("the signer info has no signer")?;
    if tag != 0x30 {
        return Err("the signer info has no signer");
    }
    let mut sid_reader = Reader::new(sid);
    let (tag, issuer) = sid_reader
        .tlv_full()
        .ok_or("the signer info has no issuer")?;
    if tag != 0x30 {
        return Err("the signer info has no issuer");
    }
    let (tag, serial) = sid_reader.tlv().ok_or("the signer info has no serial")?;
    if tag != 0x02 {
        return Err("the signer info has no serial");
    }
    fields.tlv().ok_or("the signer info is short")?;
    let (tag, signed_body, signed_tlv) = fields
        .tlv_span()
        .ok_or("the signature has no signed attributes")?;
    if tag != 0xa0 {
        return Err("the signature has no signed attributes");
    }
    fields.tlv().ok_or("the signer info is short")?;
    let (tag, signature) = fields.tlv().ok_or("the signature value is missing")?;
    if tag != 0x04 {
        return Err("the signature value is missing");
    }
    let unsigned_body = match fields.tlv_span() {
        Some((0xa1, body, _)) => Some(body),
        Some(_) => return Err("the signer info is broken"),
        None => None,
    };
    Ok(Parts {
        certs,
        issuer,
        serial,
        signed_tlv,
        signed_body,
        signature,
        unsigned_body,
        econtent,
    })
}

fn econtent_octets(encap: &[u8]) -> Option<&[u8]> {
    let mut reader = Reader::new(encap);
    reader.tlv()?;
    let (tag, explicit) = reader.tlv()?;
    if tag != 0xa0 {
        return None;
    }
    let mut inner = Reader::new(explicit);
    let (tag, octets) = inner.tlv()?;
    if tag == 0x04 { Some(octets) } else { None }
}

fn tst_imprint(tst: &[u8]) -> Option<[u8; 32]> {
    let mut reader = Reader::new(tst);
    let (tag, body) = reader.tlv()?;
    if tag != 0x30 {
        return None;
    }
    let mut inner = Reader::new(body);
    inner.tlv()?;
    inner.tlv()?;
    let (tag, imprint) = inner.tlv()?;
    if tag != 0x30 {
        return None;
    }
    let mut imprint = Reader::new(imprint);
    imprint.tlv()?;
    let (tag, hash) = imprint.tlv()?;
    if tag != 0x04 || hash.len() != 32 {
        return None;
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(hash);
    Some(out)
}

fn attribute_value<'a>(attrs: &'a [u8], oid: &[u8]) -> Option<&'a [u8]> {
    let mut reader = Reader::new(attrs);
    while !reader.done() {
        let (tag, body) = reader.tlv()?;
        if tag != 0x30 {
            return None;
        }
        let mut attr = Reader::new(body);
        let (tag, _, found) = attr.tlv_span()?;
        if tag == 0x06 && found == oid {
            let (tag, value) = attr.tlv()?;
            if tag != 0x31 {
                return None;
            }
            return Some(value);
        }
    }
    None
}

fn octet_of(value: &[u8]) -> Option<[u8; 32]> {
    let mut reader = Reader::new(value);
    let (tag, bytes) = reader.tlv()?;
    if tag != 0x04 || bytes.len() != 32 {
        return None;
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(bytes);
    Some(out)
}

fn sequences(body: &[u8]) -> Option<Vec<&[u8]>> {
    let mut reader = Reader::new(body);
    let mut out = Vec::new();
    while !reader.done() {
        let (tag, _, full) = reader.tlv_span()?;
        if tag != 0x30 {
            return None;
        }
        out.push(full);
    }
    Some(out)
}

fn matching_cert<'a>(certs: &[&'a [u8]], issuer: &[u8], serial: &[u8]) -> Option<&'a [u8]> {
    certs.iter().copied().find(|der| {
        X509Certificate::from_der(der)
            .ok()
            .is_some_and(|(_, cert)| {
                cert.issuer().as_raw() == issuer && cert.raw_serial() == serial
            })
    })
}

fn der_value(bytes: &[u8]) -> Option<&[u8]> {
    let mut reader = Reader::new(bytes);
    let start = reader.i;
    reader.tlv_span()?;
    Some(&bytes[start..reader.i])
}

struct Reader<'a> {
    input: &'a [u8],
    i: usize,
}

impl<'a> Reader<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self { input, i: 0 }
    }

    fn done(&self) -> bool {
        self.i >= self.input.len()
    }

    fn tlv(&mut self) -> Option<(u8, &'a [u8])> {
        let (tag, body, _) = self.tlv_span()?;
        Some((tag, body))
    }

    fn tlv_full(&mut self) -> Option<(u8, &'a [u8])> {
        let (tag, _, full) = self.tlv_span()?;
        Some((tag, full))
    }

    fn tlv_span(&mut self) -> Option<(u8, &'a [u8], &'a [u8])> {
        let start = self.i;
        let tag = *self.input.get(self.i)?;
        if tag & 0x1f == 0x1f {
            return None;
        }
        let (len, used) = read_len(self.input.get(self.i + 1..)?)?;
        let body_at = self.i + 1 + used;
        let end = body_at.checked_add(len)?;
        if end > self.input.len() {
            return None;
        }
        let body = &self.input[body_at..end];
        self.i = end;
        Some((tag, body, &self.input[start..end]))
    }
}

fn read_len(input: &[u8]) -> Option<(usize, usize)> {
    let first = *input.first()?;
    if first < 128 {
        return Some((first as usize, 1));
    }
    let count = (first & 0x7f) as usize;
    if count == 0 || count > 3 || input.len() < 1 + count {
        return None;
    }
    let mut len = 0usize;
    for byte in &input[1..1 + count] {
        len = (len << 8) | *byte as usize;
    }
    Some((len, 1 + count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair};
    use rcgen::{CertificateParams, DnType, KeyPair, KeyUsagePurpose};

    fn key_and_cert() -> (EcdsaKeyPair, Vec<u8>) {
        let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("a key");
        let mut params = CertificateParams::default();
        params.distinguished_name = rcgen::DistinguishedName::new();
        params
            .distinguished_name
            .push(DnType::CommonName, "fixture");
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        let cert = params
            .self_signed(&key)
            .expect("a certificate")
            .der()
            .to_vec();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, key.serialized_der())
            .expect("a p256 key");
        (pair, cert)
    }

    fn timestamp_key() -> (EcdsaKeyPair, Vec<u8>) {
        let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("a timestamp key");
        let cert = crate::timestamp::fixture_certificate(&key);
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, key.serialized_der())
            .expect("a p256 key");
        (pair, cert.der().to_vec())
    }

    #[test]
    fn a_detached_cades_signature_verifies_with_its_timestamp() {
        let (signer, cert) = key_and_cert();
        let (tsa, tsa_cert) = timestamp_key();
        let message = [9u8; 32];
        let cms = detached(
            &cert,
            &[],
            &message,
            |digest| sign_p256(&signer, digest),
            |imprint| timestamp_token(&tsa_cert, imprint, |digest| sign_p256(&tsa, digest)),
        )
        .expect("a cms");
        let imprint = cms_over(&cms, &message).expect("it holds");
        assert!(cms_over(&cms, &[0u8; 32]).is_err());
        assert_ne!(imprint, [0u8; 32]);
        assert!(
            cms.windows(OID_SIGNED_DATA.len())
                .any(|window| window == OID_SIGNED_DATA)
        );
        assert!(
            cms.windows(OID_TST_INFO.len())
                .any(|window| window == OID_TST_INFO)
        );
    }
}
