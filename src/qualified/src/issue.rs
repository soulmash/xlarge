//! Issue a qualified signature: check, sign, timestamp, row (spec 159).

use std::sync::Mutex;

use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair};

use crate::check::{Accepted, Refusal, Revocation, Roots, check};
use crate::cms;
use crate::pades::{self, ValidationData, file_digest};
use crate::signers::{DocumentKind, SignerList};
use crate::timestamp::Timestamp;

/// Signs a digest without exposing a private key.
pub trait Card {
    /// Sign `digest`. The private key does not appear in the result.
    fn sign_digest(&self, digest: &[u8; 32]) -> Result<Vec<u8>, &'static str>;
}

/// A stand-in card. The key lives only here.
pub struct FakeCard {
    signed: Mutex<Vec<[u8; 32]>>,
    key: EcdsaKeyPair,
    pkcs8: Vec<u8>,
}

impl FakeCard {
    /// A card whose private key is this PKCS#8 document. The server never receives it.
    pub fn from_pkcs8(pkcs8: &[u8]) -> Result<Self, &'static str> {
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8)
            .map_err(|_| "the card could not be read")?;
        Ok(Self {
            signed: Mutex::new(Vec::new()),
            key,
            pkcs8: pkcs8.to_vec(),
        })
    }

    /// The private key this stand-in holds. Tests prove it never left.
    pub fn key(&self) -> &[u8] {
        &self.pkcs8
    }

    /// Digests this stand-in was asked to sign, in order.
    pub fn signed(&self) -> Vec<[u8; 32]> {
        self.signed.lock().expect("the fake-card lock").clone()
    }
}

/// A signature the card already made. The private key is not here.
pub struct Presented {
    signature: Vec<u8>,
}

impl Presented {
    /// A signature returned by the signer's computer.
    pub fn new(signature: Vec<u8>) -> Self {
        Self { signature }
    }
}

impl Card for Presented {
    fn sign_digest(&self, _digest: &[u8; 32]) -> Result<Vec<u8>, &'static str> {
        if self.signature.is_empty() {
            return Err("the card did not sign");
        }
        Ok(self.signature.clone())
    }
}

impl Card for FakeCard {
    fn sign_digest(&self, digest: &[u8; 32]) -> Result<Vec<u8>, &'static str> {
        self.signed
            .lock()
            .expect("the fake-card lock")
            .push(*digest);
        cms::sign_p256(&self.key, digest)
    }
}

/// The row `kind = 'qualified'` records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualifiedRow {
    /// Always `qualified`.
    pub kind: String,
    /// SHA-256 of the finished file, hex.
    pub digest: String,
    /// The national id that signed.
    pub signer: String,
    /// The certificate's issuer, as the subject of the root.
    pub issuer: String,
    /// The certificate's serial, hex.
    pub serial: String,
}

/// A signed file and its qualified row.
#[derive(Debug, Clone)]
pub struct Issued {
    /// The PDF with the signature and the timestamp inside.
    pub pdf: Vec<u8>,
    /// The row we store.
    pub row: QualifiedRow,
}

/// Why issuing failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueError {
    /// The certificate was refused.
    Refusal(Refusal),
    /// The card, the timestamp or the PDF could not finish.
    Failed(&'static str),
}

impl From<Refusal> for IssueError {
    fn from(refusal: Refusal) -> Self {
        Self::Refusal(refusal)
    }
}

/// Everything one qualified signature needs.
pub struct Request<'a> {
    /// The PDF to sign.
    pub pdf: &'a [u8],
    /// The signer's certificate.
    pub cert_der: &'a [u8],
    /// Issuer certificates, root last.
    pub chain: &'a [&'a [u8]],
    /// Roots treated as on BTK's list.
    pub roots: &'a Roots,
    /// People named for this kind.
    pub signers: &'a SignerList,
    /// The kind being signed.
    pub kind: DocumentKind,
    /// Signing time, as seconds since the Unix epoch.
    pub at: i64,
    /// OCSP, then CRL.
    pub revocation: &'a dyn Revocation,
    /// The card that signs the digest.
    pub card: &'a dyn Card,
    /// The timestamp server.
    pub timestamp: &'a dyn Timestamp,
}

/// The digest the card is asked to sign for this PDF and certificate.
///
/// The same inputs produce the same digest inside [`issue`], so a signature
/// made on the signer's computer embeds without the key coming here.
pub fn card_digest(
    pdf: &[u8],
    at: i64,
    cert_der: &[u8],
    revocation: &dyn Revocation,
) -> Result<[u8; 32], IssueError> {
    let prepared = pades::prepare_with(pdf, at, &evidence(cert_der, revocation))
        .map_err(IssueError::Failed)?;
    cms::signing_digest(cert_der, &prepared.digest()).map_err(IssueError::Failed)
}

/// Check the certificate, sign the byte-range digest on the card, embed the
/// signature and a timestamp, and write the qualified row.
pub fn issue(request: Request<'_>) -> Result<Issued, IssueError> {
    let accepted = check(
        request.cert_der,
        request.chain,
        request.roots,
        request.signers,
        request.kind,
        request.at,
        request.revocation,
    )?;
    finish(&request, accepted)
}

fn finish(request: &Request<'_>, accepted: Accepted) -> Result<Issued, IssueError> {
    let prepared = pades::prepare_with(
        request.pdf,
        request.at,
        &evidence(request.cert_der, request.revocation),
    )
    .map_err(IssueError::Failed)?;
    let cms_bytes = cms::detached(
        request.cert_der,
        request.chain,
        &prepared.digest(),
        |digest| request.card.sign_digest(digest),
        |imprint| request.timestamp.stamp(imprint),
    )
    .map_err(IssueError::Failed)?;
    let finished = pades::embed_signature(prepared, &cms_bytes).map_err(IssueError::Failed)?;
    // The token is in the file now. A stamp that stopped before this is not a line.
    request.timestamp.note_embedded();
    let (issuer, serial) = issuer_and_serial(request.cert_der, request.chain);
    let row = QualifiedRow {
        kind: "qualified".into(),
        digest: hex::encode(file_digest(&finished)),
        signer: accepted.national_id,
        issuer,
        serial,
    };
    Ok(Issued { pdf: finished, row })
}

/// OCSP when it answered, otherwise the CRL. The check has already refused
/// a certificate with neither, so a signed file embeds the answer it used.
fn evidence(cert_der: &[u8], revocation: &dyn Revocation) -> ValidationData {
    if revocation.ocsp(cert_der).is_some() {
        ValidationData {
            ocsp: revocation.ocsp_bytes(cert_der),
            crl: None,
        }
    } else {
        ValidationData {
            ocsp: None,
            crl: revocation.crl_bytes(cert_der),
        }
    }
}

/// Whether `pdf` is still the file whose digest we stored.
pub fn still_the_file(row: &QualifiedRow, pdf: &[u8]) -> bool {
    row.digest == hex::encode(file_digest(pdf))
}

fn issuer_and_serial(cert_der: &[u8], chain: &[&[u8]]) -> (String, String) {
    use x509_parser::prelude::*;
    let serial = X509Certificate::from_der(cert_der)
        .ok()
        .map(|(_, cert)| hex::encode(cert.raw_serial()))
        .unwrap_or_default();
    let issuer = chain
        .last()
        .and_then(|der| X509Certificate::from_der(der).ok())
        .map(|(_, root)| root.subject().to_string())
        .unwrap_or_default();
    (issuer, serial)
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use super::*;
    use crate::account::{Account, Desk, HostKey, ScriptedProvider, Servers};
    use crate::check::{Revoked, Roots};
    use crate::cms::check_signed_pdf;
    use crate::pades::{byte_range_digest, contents_hex};
    use crate::signers::Signer;
    use crate::timestamp::{FakeTimestamp, SilentTimestamp};
    use rcgen::{
        BasicConstraints, CertificateParams, CertifiedIssuer, CustomExtension, DnType, IsCa,
        KeyPair, KeyUsagePurpose,
    };

    const NAMED: &str = "10000000146";
    const QC_STATEMENTS: &[u64] = &[1, 3, 6, 1, 5, 5, 7, 1, 3];
    const QC_STATEMENTS_DER: &[u8] = &[
        0x30, 0x0a, 0x30, 0x08, 0x06, 0x06, 0x04, 0x00, 0x8e, 0x46, 0x01, 0x01,
    ];
    const SERIAL_NUMBER: &[u64] = &[2, 5, 4, 5];

    struct OcspGood;
    impl Revocation for OcspGood {
        fn ocsp(&self, _cert_der: &[u8]) -> Option<Revoked> {
            Some(Revoked::Good)
        }
        fn crl(&self, _cert_der: &[u8]) -> Option<Revoked> {
            None
        }
        fn ocsp_bytes(&self, _cert_der: &[u8]) -> Option<Vec<u8>> {
            Some(ocsp_fixture())
        }
    }

    /// A successful OCSPResponse (RFC 6960) whose basic response is a marker.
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

    struct Kit {
        roots: Roots,
        signers: SignerList,
        root: Vec<u8>,
        cert: Vec<u8>,
        /// PKCS#8 of the leaf. It stays in the card; `issue` never receives it.
        leaf_key: Vec<u8>,
        now: i64,
    }

    fn kit() -> Kit {
        let root_key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("a root key");
        let mut ca = CertificateParams::default();
        ca.distinguished_name = rcgen::DistinguishedName::new();
        ca.distinguished_name
            .push(DnType::CommonName, "fixture BTK root");
        ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        let issuer = CertifiedIssuer::self_signed(ca, root_key).expect("a root");
        let root = issuer.der().to_vec();
        let mut leaf = CertificateParams::default();
        leaf.distinguished_name = rcgen::DistinguishedName::new();
        leaf.distinguished_name
            .push(DnType::CommonName, "fixture signer");
        leaf.distinguished_name
            .push(DnType::CustomDnType(SERIAL_NUMBER.to_vec()), NAMED);
        leaf.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        leaf.custom_extensions
            .push(CustomExtension::from_oid_content(
                QC_STATEMENTS,
                QC_STATEMENTS_DER.to_vec(),
            ));
        let leaf_key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("a leaf key");
        let cert = leaf
            .signed_by(&leaf_key, &issuer)
            .expect("a leaf")
            .der()
            .to_vec();
        let leaf_key = leaf_key.serialized_der().to_vec();
        Kit {
            roots: Roots::treating(&[&root]),
            signers: SignerList::new(vec![Signer {
                person: "Ada".into(),
                national_id: NAMED.into(),
                kind: DocumentKind::Report,
            }]),
            root,
            cert,
            leaf_key,
            now: 1_700_000_000,
        }
    }

    /// A tagged page with one word, so the structure tree has a parent tree.
    fn text_page() -> Vec<u8> {
        use typst_as_lib::TypstEngine;
        let source = "#set page(width: 140pt, height: 90pt, margin: 12pt)\nHello\n";
        let engine = TypstEngine::builder()
            .main_file(source)
            .fonts(xlarge_platform::fonts::typst())
            .build();
        let document = engine
            .compile::<typst_layout::PagedDocument>()
            .output
            .expect("typst compiled the page");
        typst_pdf::pdf(&document, &typst_pdf::PdfOptions::default()).expect("typst wrote the pdf")
    }

    /// The page Typst wrote. No text, so the file stays a page and a rectangle.
    fn typst_page() -> &'static [u8] {
        static PAGE: OnceLock<Vec<u8>> = OnceLock::new();
        PAGE.get_or_init(|| {
            use typst_as_lib::TypstEngine;
            let source = "#set page(width: 140pt, height: 90pt, margin: 12pt)\n#rect(width: 40pt, height: 20pt)\n";
            let engine = TypstEngine::builder()
                .main_file(source)
                .fonts(xlarge_platform::fonts::typst())
                .build();
            let document = engine
                .compile::<typst_layout::PagedDocument>()
                .output
                .expect("typst compiled the page");
            let pdf = typst_pdf::pdf(&document, &typst_pdf::PdfOptions::default())
                .expect("typst wrote the pdf");
            assert!(pdf.starts_with(b"%PDF-"), "typst-pdf 0.15 wrote this file");
            assert!(
                pdf.len() < 80_000,
                "the page is {} bytes, too large to flip every byte",
                pdf.len()
            );
            pdf
        })
    }

    struct StandIns {
        card: FakeCard,
        timestamp: FakeTimestamp,
        tsa_key: Vec<u8>,
    }

    fn stand_ins(kit: &Kit) -> StandIns {
        let card = FakeCard::from_pkcs8(&kit.leaf_key).expect("a card");
        let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("a timestamp key");
        let cert = crate::timestamp::fixture_certificate(&key);
        let tsa_key = key.serialized_der().to_vec();
        let timestamp = FakeTimestamp::with_key(&tsa_key, cert.der()).expect("a timestamp server");
        StandIns {
            card,
            timestamp,
            tsa_key,
        }
    }

    fn request<'a>(
        kit: &'a Kit,
        pdf: &'a [u8],
        chain: &'a [&'a [u8]],
        card: &'a dyn Card,
        timestamp: &'a dyn Timestamp,
    ) -> Request<'a> {
        Request {
            pdf,
            cert_der: &kit.cert,
            chain,
            roots: &kit.roots,
            signers: &kit.signers,
            kind: DocumentKind::Report,
            at: kit.now,
            revocation: &OcspGood,
            card,
            timestamp,
        }
    }

    fn holds(haystack: &[u8], needle: &[u8]) -> bool {
        !needle.is_empty()
            && haystack
                .windows(needle.len())
                .any(|window| window == needle)
    }

    /// `(range1_len, range2_start, range2_len)` from the signature dictionary.
    fn byte_range_of(pdf: &[u8]) -> (usize, usize, usize) {
        let tag = b"/ByteRange [";
        let at = pdf
            .windows(tag.len())
            .rposition(|window| window == tag)
            .expect("a byte range");
        let rest = std::str::from_utf8(&pdf[at + tag.len()..at + tag.len() + 48]).expect("text");
        let nums: Vec<usize> = rest
            .split(|c: char| c == ']' || c.is_ascii_whitespace())
            .filter(|part| !part.is_empty())
            .take(4)
            .map(|part| part.parse().expect("a number"))
            .collect();
        assert_eq!(nums.len(), 4, "four byte-range numbers");
        (nums[1], nums[2], nums[3])
    }

    #[test]
    fn a_typst_pdf_carries_a_cms_signature_a_timestamp_and_a_qualified_row() {
        let kit = kit();
        let page = typst_page();
        let stand = stand_ins(&kit);
        let chain: &[&[u8]] = &[&kit.root];
        let issued =
            issue(request(&kit, page, chain, &stand.card, &stand.timestamp)).expect("issued");
        assert!(
            issued.pdf.starts_with(page),
            "the typst bytes stay a prefix"
        );
        assert!(
            issued
                .pdf
                .windows(b"/Type /Sig".len())
                .any(|w| w == b"/Type /Sig")
        );
        assert!(
            issued
                .pdf
                .windows(b"/ETSI.CAdES.detached".len())
                .any(|w| w == b"/ETSI.CAdES.detached")
        );
        assert!(issued.pdf.windows(b"/Prev ".len()).any(|w| w == b"/Prev "));
        let signed = check_signed_pdf(&issued.pdf).expect("the cms and the timestamp hold");
        assert_eq!(stand.timestamp.stamped(), vec![signed.signature_imprint]);
        assert_eq!(stand.card.signed().len(), 1);
        assert_ne!(stand.card.signed()[0], signed.byte_range);
        assert_eq!(issued.row.kind, "qualified");
        assert_eq!(issued.row.signer, NAMED);
        assert!(issued.row.issuer.contains("fixture BTK root"));
        assert!(!issued.row.serial.is_empty());
        assert!(still_the_file(&issued.row, &issued.pdf));
        assert!(!holds(&issued.pdf, stand.card.key()));
        assert!(!holds(&issued.pdf, &stand.tsa_key));
        let fields = [
            issued.row.kind.as_str(),
            issued.row.digest.as_str(),
            issued.row.signer.as_str(),
            issued.row.issuer.as_str(),
            issued.row.serial.as_str(),
        ];
        let key_hex = hex::encode(stand.card.key());
        for field in fields {
            assert!(!holds(field.as_bytes(), stand.card.key()));
            assert!(!field.contains(&key_hex));
        }
    }

    #[test]
    fn a_signature_made_outside_the_server_embeds_and_the_key_stays_out() {
        let kit = kit();
        let stand = stand_ins(&kit);
        let page = typst_page();
        let chain: &[&[u8]] = &[&kit.root];
        let digest = card_digest(page, kit.now, &kit.cert, &OcspGood).expect("the card's digest");
        let signature = stand.card.sign_digest(&digest).expect("the card signed");
        assert!(!holds(&signature, stand.card.key()));
        let presented = Presented::new(signature);
        let issued =
            issue(request(&kit, page, chain, &presented, &stand.timestamp)).expect("issued");
        assert!(check_signed_pdf(&issued.pdf).is_ok());
        assert!(still_the_file(&issued.row, &issued.pdf));
        assert!(!holds(&issued.pdf, stand.card.key()));
        let pin = b"a-card-pin";
        assert!(!holds(&issued.pdf, pin));
        assert!(!issued.row.digest.contains("a-card-pin"));
    }

    #[test]
    fn one_changed_byte_outside_contents_fails_the_check() {
        let kit = kit();
        let stand = stand_ins(&kit);
        let chain: &[&[u8]] = &[&kit.root];
        let issued = issue(request(
            &kit,
            typst_page(),
            chain,
            &stand.card,
            &stand.timestamp,
        ))
        .expect("issued");
        let (start, end) = contents_hex(&issued.pdf).expect("contents");
        let (range1, range2, range2_len) = byte_range_of(&issued.pdf);
        assert_eq!(range1, start, "the first range stops at the hex digits");
        assert_eq!(
            range2, end,
            "the second range starts at the closing bracket"
        );
        assert_eq!(range2 + range2_len, issued.pdf.len());
        let digest = byte_range_digest(&issued.pdf).expect("digest");
        let mut tampered = issued.pdf.clone();
        for index in 0..tampered.len() {
            let in_hex = (start..end).contains(&index);
            let in_range = index < range1 || (index >= range2 && index < range2 + range2_len);
            assert_eq!(in_hex, !in_range, "byte {index} is on exactly one side");
            if in_hex {
                continue;
            }
            let saved = tampered[index];
            tampered[index] ^= 1;
            assert_ne!(
                byte_range_digest(&tampered).ok(),
                Some(digest),
                "byte {index} is outside /Contents and the digest did not change"
            );
            tampered[index] = saved;
        }
        let mut inside = issued.pdf.clone();
        inside[start] ^= 1;
        assert_eq!(byte_range_digest(&inside).expect("digest"), digest);
        let samples = [0, start.saturating_sub(1), end, issued.pdf.len() - 1];
        for index in samples {
            let mut tampered = issued.pdf.clone();
            tampered[index] ^= 1;
            assert!(check_signed_pdf(&tampered).is_err(), "byte {index}");
            assert!(!still_the_file(&issued.row, &tampered));
        }
        assert!(still_the_file(&issued.row, &issued.pdf));
        assert!(check_signed_pdf(&issued.pdf).is_ok());
    }

    #[test]
    fn a_silent_timestamp_does_not_produce_a_file() {
        let kit = kit();
        let stand = stand_ins(&kit);
        let chain: &[&[u8]] = &[&kit.root];
        let err = issue(request(
            &kit,
            typst_page(),
            chain,
            &stand.card,
            &SilentTimestamp,
        ))
        .expect_err("no stamp");
        assert!(matches!(err, IssueError::Failed(_)));
        assert_eq!(stand.card.signed().len(), 1);
    }

    #[test]
    fn the_ocsp_response_is_in_the_dss_dictionary() {
        let kit = kit();
        let stand = stand_ins(&kit);
        let chain: &[&[u8]] = &[&kit.root];
        let issued = issue(request(
            &kit,
            typst_page(),
            chain,
            &stand.card,
            &stand.timestamp,
        ))
        .expect("issued");
        let ocsp = ocsp_fixture();
        let added = &issued.pdf[typst_page().len()..];
        assert!(holds(added, b"/Type /DSS"));
        assert!(holds(added, b"/OCSPs"));
        assert!(!holds(added, b"/CRLs"));
        assert!(holds(added, b"/Type /OCSP"));
        assert!(holds(&issued.pdf, &ocsp));
        let at = issued
            .pdf
            .windows(ocsp.len())
            .position(|window| window == ocsp.as_slice())
            .expect("the ocsp bytes");
        let (range1, range2, range2_len) = byte_range_of(&issued.pdf);
        let inside = at < range1 || (at >= range2 && at + ocsp.len() <= range2 + range2_len);
        assert!(
            inside,
            "the revocation evidence is inside the signed byte range"
        );
        assert!(check_signed_pdf(&issued.pdf).is_ok());
        let (start, end) = contents_hex(&issued.pdf).expect("contents");
        let cms = hex::decode(&issued.pdf[start..end]).expect("hex");
        assert!(
            holds(&cms, &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x08]),
            "the embedded timestamp certificate carries the timeStamping key usage"
        );
    }

    #[test]
    fn the_crl_is_in_the_dss_when_ocsp_does_not_answer() {
        let crl = b"\x30\x0bfixture-crl".to_vec();
        struct CrlOnly {
            bytes: Vec<u8>,
        }
        impl Revocation for CrlOnly {
            fn ocsp(&self, _cert_der: &[u8]) -> Option<Revoked> {
                None
            }
            fn crl(&self, _cert_der: &[u8]) -> Option<Revoked> {
                Some(Revoked::Good)
            }
            fn crl_bytes(&self, _cert_der: &[u8]) -> Option<Vec<u8>> {
                Some(self.bytes.clone())
            }
        }
        let kit = kit();
        let stand = stand_ins(&kit);
        let chain: &[&[u8]] = &[&kit.root];
        let mut asked = request(&kit, typst_page(), chain, &stand.card, &stand.timestamp);
        let source = CrlOnly { bytes: crl.clone() };
        asked.revocation = &source;
        let issued = issue(asked).expect("issued");
        let added = &issued.pdf[typst_page().len()..];
        assert!(holds(added, b"/Type /DSS"));
        assert!(holds(added, b"/CRLs"));
        assert!(holds(added, b"/Type /CRL"));
        assert!(!holds(added, b"/OCSPs"));
        assert!(!holds(added, b"/Type /OCSP"));
        assert!(holds(&issued.pdf, &crl));
        assert!(check_signed_pdf(&issued.pdf).is_ok());
    }

    #[test]
    fn the_signature_widget_is_in_the_structure_tree() {
        let kit = kit();
        let stand = stand_ins(&kit);
        let chain: &[&[u8]] = &[&kit.root];
        let original = text_page();
        let issued = issue(request(
            &kit,
            &original,
            chain,
            &stand.card,
            &stand.timestamp,
        ))
        .expect("issued");
        let added = &issued.pdf[original.len()..];
        assert!(holds(added, b"/Type /OBJR"));
        assert!(holds(added, b"/S /Form"));
        assert!(holds(added, b"/StructParent"));
        assert!(
            holds(added, b"0 3 0 R"),
            "the existing parent-tree entry stays"
        );
        assert!(holds(added, b"/ParentTreeNextKey 2"));
        let annot = widget_id(&issued.pdf);
        assert!(
            holds(added, format!("/Obj {annot} 0 R").as_bytes()),
            "the structure element names the widget"
        );
        assert!(check_signed_pdf(&issued.pdf).is_ok());
        let empty = issue(request(
            &kit,
            typst_page(),
            chain,
            &stand.card,
            &stand.timestamp,
        ))
        .expect("the empty tagged page");
        let added = &empty.pdf[typst_page().len()..];
        assert!(holds(added, b"/Type /OBJR"));
        assert!(holds(added, b"/ParentTreeNextKey 1"));
    }

    #[test]
    fn a_signed_page_embeds_only_the_product_s_fonts() {
        let kit = kit();
        let stand = stand_ins(&kit);
        let chain: &[&[u8]] = &[&kit.root];
        let original = text_page();
        let issued = issue(request(
            &kit,
            &original,
            chain,
            &stand.card,
            &stand.timestamp,
        ))
        .expect("issued");
        for pdf in [&original, &issued.pdf] {
            let embedded = xlarge_platform::fonts::embedded_in(pdf).expect("lopdf opens the pdf");
            assert!(!embedded.is_empty(), "the page embeds no font at all");
            assert_eq!(
                xlarge_platform::fonts::outside_the_set(pdf).expect("lopdf opens the pdf"),
                Vec::<String>::new(),
                "embedded: {embedded:?}"
            );
        }
    }

    fn company_desk<'a>(
        price: Option<u64>,
        turktrust: &'a ScriptedProvider,
        etugra: &'a ScriptedProvider,
    ) -> (HostKey, Account, Desk<'a>) {
        let key = HostKey::from_bytes(&[3u8; 32]).expect("a key");
        let account =
            Account::hosted(&key, "12345678", "company-timestamp-password", price).expect("sealed");
        let desk = Desk::hosted(&account, &key, Servers { turktrust, etugra })
            .expect("the company account");
        (key, account, desk)
    }

    #[test]
    fn a_hosted_stamp_is_one_line_and_the_password_stays_out_of_the_file() {
        let kit = kit();
        let stand = stand_ins(&kit);
        let chain: &[&[u8]] = &[&kit.root];
        let turktrust = ScriptedProvider::answering();
        let etugra = ScriptedProvider::answering();
        let (_key, _account, desk) = company_desk(Some(275), &turktrust, &etugra);
        let issued = issue(request(&kit, typst_page(), chain, &stand.card, &desk)).expect("issued");
        assert!(check_signed_pdf(&issued.pdf).is_ok());
        assert_eq!(desk.asked(), vec!["turktrust"]);
        assert!(etugra.seen().is_empty());
        assert_eq!(desk.lines().len(), 1);
        assert_eq!(desk.lines()[0].provider, "turktrust");
        assert_eq!(desk.lines()[0].price, Some(275));
        assert!(!holds(&issued.pdf, b"company-timestamp-password"));
        assert!(!holds(&issued.pdf, b"12345678"));
        assert!(!holds(
            &turktrust.seen()[0].request,
            b"company-timestamp-password"
        ));
    }

    #[test]
    fn a_missing_timestamp_account_does_not_sign_the_file() {
        let kit = kit();
        let stand = stand_ins(&kit);
        let chain: &[&[u8]] = &[&kit.root];
        let turktrust = ScriptedProvider::answering();
        let etugra = ScriptedProvider::answering();
        let desk = Desk::missing(Servers {
            turktrust: &turktrust,
            etugra: &etugra,
        });
        let err =
            issue(request(&kit, typst_page(), chain, &stand.card, &desk)).expect_err("missing");
        assert_eq!(err, IssueError::Failed("the timestamp account is missing"));
        assert!(turktrust.seen().is_empty());
        assert!(etugra.seen().is_empty());
        assert!(desk.lines().is_empty());
    }

    #[test]
    fn neither_timestamp_provider_signs_the_file_or_writes_a_line() {
        let kit = kit();
        let stand = stand_ins(&kit);
        let chain: &[&[u8]] = &[&kit.root];
        let turktrust = ScriptedProvider::silent();
        let etugra = ScriptedProvider::silent();
        let (_key, _account, desk) = company_desk(None, &turktrust, &etugra);
        let err =
            issue(request(&kit, typst_page(), chain, &stand.card, &desk)).expect_err("no stamp");
        assert_eq!(
            err,
            IssueError::Failed("neither timestamp provider returned a stamp")
        );
        assert_eq!(desk.asked(), vec!["turktrust", "etugra"]);
        assert!(desk.lines().is_empty());
    }

    #[test]
    fn a_self_hosted_stamp_is_in_the_file_and_not_on_the_xlarge_bill() {
        let kit = kit();
        let stand = stand_ins(&kit);
        let chain: &[&[u8]] = &[&kit.root];
        let account = Account::self_hosted("lab-user", "lab-secret").expect("the laboratory");
        let turktrust = ScriptedProvider::answering();
        let etugra = ScriptedProvider::answering();
        let desk = Desk::on_box(
            &account,
            Servers {
                turktrust: &turktrust,
                etugra: &etugra,
            },
        );
        let issued = issue(request(&kit, typst_page(), chain, &stand.card, &desk)).expect("issued");
        assert!(check_signed_pdf(&issued.pdf).is_ok());
        assert!(desk.lines().is_empty());
        assert_eq!(turktrust.seen()[0].password, "lab-secret");
        assert!(!holds(&issued.pdf, b"lab-secret"));
        assert!(!holds(&issued.pdf, b"company-timestamp-password"));
    }

    fn widget_id(pdf: &[u8]) -> u32 {
        let tag = b"/Annots [";
        let at = pdf
            .windows(tag.len())
            .rposition(|window| window == tag)
            .expect("annotations");
        let rest = &pdf[at + tag.len()..];
        let end = rest.iter().position(|byte| *byte == b' ').expect("a space");
        std::str::from_utf8(&rest[..end])
            .expect("text")
            .parse()
            .expect("the widget id")
    }
}
