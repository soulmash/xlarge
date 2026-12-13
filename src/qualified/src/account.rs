//! The qualified timestamp account (spec 159).
//!
//! TurkTrust is asked first and E-Tugra second, on each request. That order is
//! failover, not a choice. The call is an RFC 3161 time-stamp request. The
//! username and password ride beside the body; they are not inside it.
//!
//! The company's account is sealed on the hosted service. A self-hosted box
//! uses the laboratory's own account. The company's secret is not a setting,
//! and a takeout does not carry it. xlarge's own timestamp is not qualified
//! and is not a third try.
//!
//! Each stamp that is embedded is one line on the hosted workspace's next
//! bill, at the typed price, or with an empty price when none is typed.
//! Signing is not blocked by an empty price. A stamp that was not embedded is
//! not a line. A self-hosted laboratory pays its provider itself, so its stamp
//! is not an xlarge line. The tests talk to stand-in servers and never to a
//! network.

use std::sync::Mutex;

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use aws_lc_rs::rand::{SecureRandom, SystemRandom};

use crate::timestamp::Timestamp;

const SHA256: &[u8] = &[
    0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01,
];
/// id-signedData. A granted response whose token is not CMS is not a stamp.
const SIGNED_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];

/// The key that seals the company's timestamp account. It is not read from a
/// setting or a takeout: the hosted service passes the bytes it holds outside
/// the database.
pub struct HostKey {
    sealing: LessSafeKey,
}

impl std::fmt::Debug for HostKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HostKey")
    }
}

impl HostKey {
    /// A key from its 32 bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, &'static str> {
        let unbound = UnboundKey::new(&AES_256_GCM, bytes)
            .map_err(|_| "the timestamp account key could not be read")?;
        Ok(Self {
            sealing: LessSafeKey::new(unbound),
        })
    }

    fn seal(&self, username: &str, password: &str) -> Result<Vec<u8>, &'static str> {
        let mut sealed = encode(username, password)?;
        let mut nonce_bytes = [0u8; NONCE_LEN];
        SystemRandom::new()
            .fill(&mut nonce_bytes)
            .map_err(|_| "the timestamp account could not be sealed")?;
        self.sealing
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce_bytes),
                Aad::empty(),
                &mut sealed,
            )
            .map_err(|_| "the timestamp account could not be sealed")?;
        let mut out = nonce_bytes.to_vec();
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    fn open(&self, sealed: &[u8]) -> Result<(String, String), &'static str> {
        if sealed.len() <= NONCE_LEN {
            return Err("the timestamp account is missing");
        }
        let (nonce_bytes, rest) = sealed.split_at(NONCE_LEN);
        let nonce = Nonce::try_assume_unique_for_key(nonce_bytes)
            .map_err(|_| "the timestamp account is missing")?;
        let mut rest = rest.to_vec();
        let opened = self
            .sealing
            .open_in_place(nonce, Aad::empty(), &mut rest)
            .map_err(|_| "the timestamp account is missing")?;
        decode(opened)
    }
}

/// Where the timestamp account lives.
#[derive(Debug)]
pub enum Account {
    /// The company's account, sealed, on the hosted service.
    Hosted(HostedAccount),
    /// The laboratory's own account, on its own server.
    SelfHosted(LabAccount),
}

/// The sealed company account and the price the company typed.
#[derive(Debug)]
pub struct HostedAccount {
    sealed: Vec<u8>,
    price: Option<u64>,
}

/// The laboratory's own username and password. Not the company's.
pub struct LabAccount {
    username: String,
    password: String,
}

impl std::fmt::Debug for LabAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LabAccount")
    }
}

impl Account {
    /// Seal the company's account. An empty username or password is a missing
    /// account: nothing is sealed and nothing will be asked.
    pub fn hosted(
        key: &HostKey,
        username: &str,
        password: &str,
        price: Option<u64>,
    ) -> Result<Self, &'static str> {
        if username.is_empty() || password.is_empty() {
            return Err("the timestamp account is missing");
        }
        Ok(Self::Hosted(HostedAccount {
            sealed: key.seal(username, password)?,
            price,
        }))
    }

    /// The laboratory's own account, in the clear only on its own server.
    pub fn self_hosted(username: &str, password: &str) -> Result<Self, &'static str> {
        if username.is_empty() || password.is_empty() {
            return Err("the timestamp account is missing");
        }
        Ok(Self::SelfHosted(LabAccount {
            username: username.to_string(),
            password: password.to_string(),
        }))
    }

    /// What a takeout may include. The company account is never in it, and
    /// neither is the laboratory's password.
    pub fn takeout(&self) -> &'static [u8] {
        &[]
    }

    /// The company account is not a setting a box can switch on.
    pub fn setting(&self) -> Option<&'static str> {
        None
    }

    /// The account a self-hosted box may use. The company's account is not one.
    pub fn on_self_hosted_box(&self) -> Option<&str> {
        match self {
            Self::Hosted(_) => None,
            Self::SelfHosted(own) => Some(own.username.as_str()),
        }
    }

    #[cfg(test)]
    pub(crate) fn stored(&self) -> &[u8] {
        match self {
            Self::Hosted(hosted) => &hosted.sealed,
            Self::SelfHosted(_) => &[],
        }
    }
}

/// One embedded stamp on the hosted workspace's next monthly bill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillLine {
    /// `turktrust` or `etugra`.
    pub provider: &'static str,
    /// Minor units of the price the company typed. None means not yet priced.
    pub price: Option<u64>,
}

/// A timestamp server. The password is an argument, not part of `request`.
pub trait Provider {
    /// A response body, or nothing when this server does not answer.
    fn ask(&self, username: &str, password: &str, request: &[u8]) -> Option<Vec<u8>>;
}

/// The two qualified servers, in the order the spec names them.
pub struct Servers<'a> {
    pub turktrust: &'a dyn Provider,
    pub etugra: &'a dyn Provider,
}

struct Open {
    username: String,
    password: String,
}

struct Pending {
    provider: &'static str,
    price: Option<u64>,
}

/// The account a signature asks. It implements [`Timestamp`].
pub struct Desk<'a> {
    open: Option<Open>,
    bills: bool,
    price: Option<u64>,
    turktrust: &'a dyn Provider,
    etugra: &'a dyn Provider,
    lines: Mutex<Vec<BillLine>>,
    pending: Mutex<Option<Pending>>,
    asked: Mutex<Vec<&'static str>>,
}

impl std::fmt::Debug for Desk<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Desk")
    }
}

impl<'a> Desk<'a> {
    /// No account. Signing is refused and neither server is asked.
    pub fn missing(servers: Servers<'a>) -> Self {
        Self::blank(servers)
    }

    /// The hosted service, with the company's sealed account.
    pub fn hosted(
        account: &Account,
        key: &HostKey,
        servers: Servers<'a>,
    ) -> Result<Self, &'static str> {
        let Account::Hosted(hosted) = account else {
            return Err("the hosted service uses the company timestamp account");
        };
        let (username, password) = key.open(&hosted.sealed)?;
        let mut desk = Self::blank(servers);
        desk.open = Some(Open { username, password });
        desk.bills = true;
        desk.price = hosted.price;
        Ok(desk)
    }

    /// A self-hosted box. The company's account cannot be opened here: the key
    /// is not an argument, and a hosted account is treated as missing.
    pub fn on_box(account: &Account, servers: Servers<'a>) -> Self {
        let Account::SelfHosted(own) = account else {
            return Self::missing(servers);
        };
        let mut desk = Self::blank(servers);
        desk.open = Some(Open {
            username: own.username.clone(),
            password: own.password.clone(),
        });
        desk
    }

    fn blank(servers: Servers<'a>) -> Self {
        Self {
            open: None,
            bills: false,
            price: None,
            turktrust: servers.turktrust,
            etugra: servers.etugra,
            lines: Mutex::new(Vec::new()),
            pending: Mutex::new(None),
            asked: Mutex::new(Vec::new()),
        }
    }

    /// Lines for stamps that were embedded. Empty until [`Timestamp::note_embedded`].
    pub fn lines(&self) -> Vec<BillLine> {
        self.lines.lock().expect("the timestamp account").clone()
    }

    /// Providers asked, in order. A missing account leaves this empty.
    pub fn asked(&self) -> Vec<&'static str> {
        self.asked.lock().expect("the timestamp account").clone()
    }

    fn ask(
        &self,
        name: &'static str,
        server: &dyn Provider,
        open: &Open,
        request: &[u8],
    ) -> Option<Vec<u8>> {
        self.asked.lock().expect("the timestamp account").push(name);
        let response = server.ask(&open.username, &open.password, request)?;
        token_of(&response)
    }

    fn pend(&self, provider: &'static str) {
        if !self.bills {
            return;
        }
        *self.pending.lock().expect("the timestamp account") = Some(Pending {
            provider,
            price: self.price,
        });
    }
}

impl Timestamp for Desk<'_> {
    fn stamp(&self, digest: &[u8; 32]) -> Result<Vec<u8>, &'static str> {
        let Some(open) = self.open.as_ref() else {
            return Err("the timestamp account is missing");
        };
        let request = timestamp_request(digest);
        if let Some(token) = self.ask("turktrust", self.turktrust, open, &request) {
            self.pend("turktrust");
            return Ok(token);
        }
        if let Some(token) = self.ask("etugra", self.etugra, open, &request) {
            self.pend("etugra");
            return Ok(token);
        }
        Err("neither timestamp provider returned a stamp")
    }

    fn note_embedded(&self) {
        let pending = self.pending.lock().expect("the timestamp account").take();
        if let Some(pending) = pending {
            self.lines
                .lock()
                .expect("the timestamp account")
                .push(BillLine {
                    provider: pending.provider,
                    price: pending.price,
                });
        }
    }
}

/// RFC 3161 `TimeStampReq`: version 1, a SHA-256 imprint, `certReq` true.
/// The nonce is optional and omitted. The password is not a field.
fn timestamp_request(digest: &[u8; 32]) -> Vec<u8> {
    let alg = tlv(0x30, &join(&[SHA256, &[0x05, 0x00]]));
    let imprint = tlv(0x30, &join(&[&alg, &tlv(0x04, digest)]));
    let version = tlv(0x02, &[0x01]);
    let cert_req = tlv(0x01, &[0xff]);
    tlv(0x30, &join(&[&version, &imprint, &cert_req]))
}

/// The time-stamp token inside a granted RFC 3161 response, or nothing.
fn token_of(response: &[u8]) -> Option<Vec<u8>> {
    let (tag, body, rest) = take_body(response)?;
    if tag != 0x30 || !rest.is_empty() {
        return None;
    }
    let (status_tag, status, rest) = take_body(body)?;
    if status_tag != 0x30 {
        return None;
    }
    let (int_tag, status_bytes, _) = take_body(status)?;
    if int_tag != 0x02 || (status_bytes != [0x00] && status_bytes != [0x01]) {
        return None;
    }
    let (token_tag, token_body, leftover) = take(rest)?;
    if token_tag != 0x30 || !leftover.is_empty() {
        return None;
    }
    if !token_body
        .windows(SIGNED_DATA.len())
        .any(|window| window == SIGNED_DATA)
    {
        return None;
    }
    Some(token_body.to_vec())
}

fn take(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (tag, _body, rest) = take_body(bytes)?;
    let full = bytes.len() - rest.len();
    Some((tag, &bytes[..full], rest))
}

fn take_body(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, bytes) = bytes.split_first()?;
    let (&first, bytes) = bytes.split_first()?;
    let (len, bytes) = if first < 0x80 {
        (first as usize, bytes)
    } else {
        let width = (first & 0x7f) as usize;
        if width == 0 || width > 3 || bytes.len() < width {
            return None;
        }
        let (len_bytes, rest) = bytes.split_at(width);
        let mut len = 0usize;
        for byte in len_bytes {
            len = (len << 8) | usize::from(*byte);
        }
        (len, rest)
    };
    if bytes.len() < len {
        return None;
    }
    let (body, rest) = bytes.split_at(len);
    Some((tag, body, rest))
}

fn encode(username: &str, password: &str) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::new();
    push_text(&mut out, username)?;
    push_text(&mut out, password)?;
    Ok(out)
}

fn push_text(out: &mut Vec<u8>, text: &str) -> Result<(), &'static str> {
    let len = u32::try_from(text.len()).map_err(|_| "the timestamp account could not be sealed")?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(text.as_bytes());
    Ok(())
}

fn decode(bytes: &[u8]) -> Result<(String, String), &'static str> {
    let (username, rest) = take_text(bytes)?;
    let (password, rest) = take_text(rest)?;
    if !rest.is_empty() || username.is_empty() || password.is_empty() {
        return Err("the timestamp account is missing");
    }
    Ok((username, password))
}

fn take_text(bytes: &[u8]) -> Result<(String, &[u8]), &'static str> {
    if bytes.len() < 4 {
        return Err("the timestamp account is missing");
    }
    let mut len_bytes = [0u8; 4];
    len_bytes.copy_from_slice(&bytes[..4]);
    let len = u32::from_be_bytes(len_bytes) as usize;
    let rest = &bytes[4..];
    if rest.len() < len {
        return Err("the timestamp account is missing");
    }
    let (text, rest) = rest.split_at(len);
    let text = std::str::from_utf8(text).map_err(|_| "the timestamp account is missing")?;
    Ok((text.to_string(), rest))
}

fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 5);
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

fn join(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for part in parts {
        out.extend_from_slice(part);
    }
    out
}

/// A stand-in server. It signs a real token or stays silent. No socket.
#[cfg(test)]
pub(crate) struct ScriptedProvider {
    script: Script,
    seen: Mutex<Vec<ScriptedCall>>,
    key: aws_lc_rs::signature::EcdsaKeyPair,
    cert: Vec<u8>,
}

#[cfg(test)]
enum Script {
    Answers,
    Silent,
    Rejects,
    StatusOnly,
}

#[cfg(test)]
#[derive(Clone, Debug)]
pub(crate) struct ScriptedCall {
    pub username: String,
    pub password: String,
    pub request: Vec<u8>,
}

#[cfg(test)]
impl ScriptedProvider {
    pub(crate) fn answering() -> Self {
        Self::new(Script::Answers)
    }

    pub(crate) fn silent() -> Self {
        Self::new(Script::Silent)
    }

    pub(crate) fn rejecting() -> Self {
        Self::new(Script::Rejects)
    }

    pub(crate) fn status_only() -> Self {
        Self::new(Script::StatusOnly)
    }

    fn new(script: Script) -> Self {
        let generated =
            rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("a timestamp key");
        let cert = crate::timestamp::fixture_certificate(&generated);
        let key = aws_lc_rs::signature::EcdsaKeyPair::from_pkcs8(
            &aws_lc_rs::signature::ECDSA_P256_SHA256_ASN1_SIGNING,
            generated.serialized_der(),
        )
        .expect("a timestamp key");
        Self {
            script,
            seen: Mutex::new(Vec::new()),
            key,
            cert: cert.der().to_vec(),
        }
    }

    pub(crate) fn seen(&self) -> Vec<ScriptedCall> {
        self.seen.lock().expect("the script").clone()
    }
}

#[cfg(test)]
impl Provider for ScriptedProvider {
    fn ask(&self, username: &str, password: &str, request: &[u8]) -> Option<Vec<u8>> {
        self.seen.lock().expect("the script").push(ScriptedCall {
            username: username.to_string(),
            password: password.to_string(),
            request: request.to_vec(),
        });
        let digest = imprint_of(request)?;
        let token = crate::cms::timestamp_token(&self.cert, &digest, |digest| {
            crate::cms::sign_p256(&self.key, digest)
        })
        .ok()?;
        match self.script {
            Script::Silent => None,
            Script::Answers => Some(response(0x00, Some(&token))),
            Script::Rejects => Some(response(0x02, Some(&token))),
            Script::StatusOnly => Some(response(0x00, None)),
        }
    }
}

fn imprint_of(request: &[u8]) -> Option<[u8; 32]> {
    let (tag, body, rest) = take_body(request)?;
    if tag != 0x30 || !rest.is_empty() {
        return None;
    }
    let (ver_tag, ver, body) = take_body(body)?;
    if ver_tag != 0x02 || ver != [0x01] {
        return None;
    }
    let (imp_tag, imprint, _) = take_body(body)?;
    if imp_tag != 0x30 {
        return None;
    }
    let (alg_tag, _alg, hashed) = take_body(imprint)?;
    if alg_tag != 0x30 {
        return None;
    }
    let (oct_tag, oct, _) = take_body(hashed)?;
    if oct_tag != 0x04 || oct.len() != 32 {
        return None;
    }
    let mut digest = [0u8; 32];
    digest.copy_from_slice(oct);
    Some(digest)
}

/// The SHA-256 imprint inside an RFC 3161 time-stamp request.
pub fn request_imprint(request: &[u8]) -> Option<[u8; 32]> {
    imprint_of(request)
}

/// A granted RFC 3161 response whose token is `token`.
pub fn granted_response(token: &[u8]) -> Vec<u8> {
    response(0x00, Some(token))
}

fn response(status: u8, token: Option<&[u8]>) -> Vec<u8> {
    let info = tlv(0x30, &tlv(0x02, &[status]));
    match token {
        Some(token) => tlv(0x30, &join(&[&info, token])),
        None => tlv(0x30, &info),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = "12345678";
    const PASSWORD: &str = "company-timestamp-password";

    fn key() -> HostKey {
        HostKey::from_bytes(&[3u8; 32]).expect("a key")
    }

    fn company(price: Option<u64>) -> Account {
        Account::hosted(&key(), USER, PASSWORD, price).expect("sealed")
    }

    fn pair() -> (ScriptedProvider, ScriptedProvider) {
        (ScriptedProvider::answering(), ScriptedProvider::answering())
    }

    fn hosted<'a>(
        account: &'a Account,
        turktrust: &'a ScriptedProvider,
        etugra: &'a ScriptedProvider,
    ) -> Desk<'a> {
        Desk::hosted(account, &key(), Servers { turktrust, etugra })
            .expect("the company account opens")
    }

    fn absent(haystack: &[u8], needle: &str) -> bool {
        needle.is_empty()
            || !haystack
                .windows(needle.len())
                .any(|window| window == needle.as_bytes())
    }

    fn request_is_rfc3161(request: &[u8], digest: &[u8; 32]) {
        assert_eq!(request.first().copied(), Some(0x30));
        assert!(request.windows(digest.len()).any(|window| window == digest));
        assert!(request.windows(SHA256.len()).any(|window| window == SHA256));
        assert!(
            request
                .windows(3)
                .any(|window| window == [0x02, 0x01, 0x01])
        );
        assert!(
            request
                .windows(3)
                .any(|window| window == [0x01, 0x01, 0xff])
        );
        assert!(absent(request, USER));
        assert!(absent(request, PASSWORD));
    }

    #[test]
    fn the_request_is_rfc3161_and_turktrust_is_asked_first() {
        let account = company(Some(275));
        let (turktrust, etugra) = pair();
        let desk = hosted(&account, &turktrust, &etugra);
        let digest = [9u8; 32];
        let token = desk.stamp(&digest).expect("a stamp");
        assert!(token.windows(digest.len()).any(|window| window == digest));
        assert_eq!(desk.asked(), vec!["turktrust"]);
        assert!(etugra.seen().is_empty());
        let seen = turktrust.seen();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].username, USER);
        assert_eq!(seen[0].password, PASSWORD);
        request_is_rfc3161(&seen[0].request, &digest);
        assert!(desk.lines().is_empty(), "a stamp alone is not a line");
        desk.note_embedded();
        assert_eq!(
            desk.lines(),
            vec![BillLine {
                provider: "turktrust",
                price: Some(275),
            }]
        );
    }

    #[test]
    fn an_empty_price_is_recorded_and_does_not_block_the_stamp() {
        let account = company(None);
        let (turktrust, etugra) = pair();
        let desk = hosted(&account, &turktrust, &etugra);
        assert!(desk.stamp(&[4u8; 32]).is_ok());
        desk.note_embedded();
        assert_eq!(
            desk.lines(),
            vec![BillLine {
                provider: "turktrust",
                price: None,
            }]
        );
    }

    #[test]
    fn a_silent_turktrust_is_followed_by_etugra() {
        let account = company(Some(100));
        let turktrust = ScriptedProvider::silent();
        let etugra = ScriptedProvider::answering();
        let desk = hosted(&account, &turktrust, &etugra);
        let digest = [5u8; 32];
        let token = desk.stamp(&digest).expect("the second server");
        assert!(token.windows(digest.len()).any(|window| window == digest));
        assert_eq!(desk.asked(), vec!["turktrust", "etugra"]);
        assert_eq!(etugra.seen()[0].password, PASSWORD);
        request_is_rfc3161(&etugra.seen()[0].request, &digest);
        desk.note_embedded();
        assert_eq!(desk.lines()[0].provider, "etugra");
        assert_eq!(desk.lines()[0].price, Some(100));
    }

    #[test]
    fn a_rejection_is_not_a_stamp() {
        let account = company(Some(1));
        let turktrust = ScriptedProvider::rejecting();
        let etugra = ScriptedProvider::answering();
        let desk = hosted(&account, &turktrust, &etugra);
        assert!(desk.stamp(&[6u8; 32]).is_ok());
        assert_eq!(desk.asked(), vec!["turktrust", "etugra"]);
        desk.note_embedded();
        assert_eq!(desk.lines()[0].provider, "etugra");
    }

    #[test]
    fn a_granted_status_without_a_token_is_not_a_stamp() {
        let account = company(Some(1));
        let turktrust = ScriptedProvider::status_only();
        let etugra = ScriptedProvider::answering();
        let desk = hosted(&account, &turktrust, &etugra);
        assert!(desk.stamp(&[8u8; 32]).is_ok());
        assert_eq!(desk.asked(), vec!["turktrust", "etugra"]);
    }

    #[test]
    fn neither_provider_returns_a_stamp_and_nothing_is_billed() {
        let account = company(Some(1));
        let turktrust = ScriptedProvider::silent();
        let etugra = ScriptedProvider::rejecting();
        let desk = hosted(&account, &turktrust, &etugra);
        let err = desk.stamp(&[1u8; 32]).expect_err("no stamp");
        assert_eq!(err, "neither timestamp provider returned a stamp");
        assert!(!err.contains(PASSWORD));
        assert_eq!(desk.asked(), vec!["turktrust", "etugra"]);
        desk.note_embedded();
        assert!(desk.lines().is_empty());
    }

    #[test]
    fn a_missing_account_asks_nobody() {
        let (turktrust, etugra) = pair();
        let desk = Desk::missing(Servers {
            turktrust: &turktrust,
            etugra: &etugra,
        });
        let err = desk.stamp(&[2u8; 32]).expect_err("missing");
        assert_eq!(err, "the timestamp account is missing");
        assert!(desk.asked().is_empty());
        assert!(turktrust.seen().is_empty());
        assert!(etugra.seen().is_empty());
        desk.note_embedded();
        assert!(desk.lines().is_empty());
        assert!(Account::hosted(&key(), "", PASSWORD, None).is_err());
        assert!(Account::hosted(&key(), USER, "", None).is_err());
        assert!(Account::self_hosted("", PASSWORD).is_err());
    }

    #[test]
    fn the_company_account_is_sealed_and_a_box_cannot_read_it() {
        let account = company(None);
        assert!(!account.stored().is_empty());
        assert!(absent(account.stored(), USER));
        assert!(absent(account.stored(), PASSWORD));
        assert!(account.takeout().is_empty());
        assert!(account.setting().is_none());
        assert!(account.on_self_hosted_box().is_none());
        let other = HostKey::from_bytes(&[9u8; 32]).expect("another key");
        let (turktrust, etugra) = pair();
        let err = Desk::hosted(
            &account,
            &other,
            Servers {
                turktrust: &turktrust,
                etugra: &etugra,
            },
        )
        .expect_err("the wrong key");
        assert_eq!(err, "the timestamp account is missing");
        assert!(turktrust.seen().is_empty());
        let boxed = Desk::on_box(
            &account,
            Servers {
                turktrust: &turktrust,
                etugra: &etugra,
            },
        );
        let err = boxed
            .stamp(&[3u8; 32])
            .expect_err("no company account on the server");
        assert_eq!(err, "the timestamp account is missing");
        assert!(boxed.asked().is_empty());
        assert!(boxed.lines().is_empty());
    }

    #[test]
    fn a_self_hosted_laboratory_is_not_billed_and_uses_its_own_secret() {
        let account = Account::self_hosted("lab-user", "lab-secret").expect("the laboratory");
        assert_eq!(account.on_self_hosted_box(), Some("lab-user"));
        assert!(account.takeout().is_empty());
        assert!(absent(account.takeout(), "lab-secret"));
        assert!(account.setting().is_none());
        let (turktrust, etugra) = pair();
        let desk = Desk::on_box(
            &account,
            Servers {
                turktrust: &turktrust,
                etugra: &etugra,
            },
        );
        let digest = [7u8; 32];
        assert!(desk.stamp(&digest).is_ok());
        desk.note_embedded();
        assert!(desk.lines().is_empty());
        assert_eq!(turktrust.seen()[0].username, "lab-user");
        assert_eq!(turktrust.seen()[0].password, "lab-secret");
        assert!(absent(&turktrust.seen()[0].request, "lab-secret"));
        assert!(etugra.seen().is_empty());
        let err = Desk::hosted(
            &account,
            &key(),
            Servers {
                turktrust: &turktrust,
                etugra: &etugra,
            },
        )
        .expect_err("the laboratory account is not the company's");
        assert_eq!(err, "the hosted service uses the company timestamp account");
    }
}
