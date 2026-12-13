//! A provider that answers as a real one does, for the tests and the walk
//! (spec 074): its published configuration, its keys, and a token endpoint
//! that checks the client, the code, the return address and the PKCE
//! verifier before it signs an ID token.
//!
//! Nothing in a running server reaches it. It is reached through an egress
//! stand-in (`Egress::stand_in`), which only a test build or a debug walk
//! installs; its own host answers and no other. What the browser does at the
//! provider — sign in and come back — is `authorize`, which a test calls and
//! the walk's browser stand-in calls for it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair, RSA_PKCS1_SHA256, RsaKeyPair,
};
use base64::Engine;
use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};

use crate::egress::{Answer, Outgoing};

fn b64(bytes: impl AsRef<[u8]>) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// A key the provider signs with.
enum Signing {
    Ec(EcdsaKeyPair),
    Rsa(RsaKeyPair),
}

struct Key {
    kid: String,
    signing: Signing,
}

impl Key {
    fn ec(kid: &str) -> Self {
        Self {
            kid: kid.to_string(),
            signing: Signing::Ec(
                EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).expect("a P-256 key"),
            ),
        }
    }

    fn rsa(kid: &str) -> Self {
        Self {
            kid: kid.to_string(),
            signing: Signing::Rsa(
                RsaKeyPair::generate(aws_lc_rs::rsa::KeySize::Rsa2048).expect("an RSA key"),
            ),
        }
    }

    fn algorithm(&self) -> &'static str {
        match self.signing {
            Signing::Ec(_) => "ES256",
            Signing::Rsa(_) => "RS256",
        }
    }

    fn sign(&self, message: &[u8]) -> Vec<u8> {
        let rng = SystemRandom::new();
        match &self.signing {
            Signing::Ec(pair) => pair.sign(&rng, message).expect("signed").as_ref().to_vec(),
            Signing::Rsa(pair) => {
                let mut signature = vec![0u8; pair.public_modulus_len()];
                pair.sign(&RSA_PKCS1_SHA256, &rng, message, &mut signature)
                    .expect("signed");
                signature
            }
        }
    }

    /// The key as the provider publishes it.
    fn published(&self) -> serde_json::Value {
        match &self.signing {
            Signing::Ec(pair) => {
                // An uncompressed point: 0x04, then x and y.
                let point = pair.public_key().as_ref();
                serde_json::json!({
                    "kty": "EC", "crv": "P-256", "use": "sig", "alg": "ES256",
                    "kid": self.kid, "x": b64(&point[1..33]), "y": b64(&point[33..65]),
                })
            }
            Signing::Rsa(pair) => {
                let (n, e) = rsa_public(pair.public_key().as_ref());
                serde_json::json!({
                    "kty": "RSA", "use": "sig", "alg": "RS256",
                    "kid": self.kid, "n": b64(n), "e": b64(e),
                })
            }
        }
    }
}

/// The modulus and the exponent of an RSA public key in its DER form,
/// `SEQUENCE { INTEGER n, INTEGER e }` (RFC 8017), leading zeros taken off.
fn rsa_public(der: &[u8]) -> (Vec<u8>, Vec<u8>) {
    fn element(der: &[u8]) -> (u8, &[u8], &[u8]) {
        let tag = der[0];
        let (length, from) = if der[1] < 0x80 {
            (der[1] as usize, 2)
        } else {
            let octets = (der[1] & 0x7f) as usize;
            let length = der[2..2 + octets]
                .iter()
                .fold(0usize, |sum, byte| (sum << 8) | *byte as usize);
            (length, 2 + octets)
        };
        (tag, &der[from..from + length], &der[from + length..])
    }
    let (_, sequence, _) = element(der);
    let (_, n, rest) = element(sequence);
    let (_, e, _) = element(rest);
    let trimmed = |bytes: &[u8]| {
        let start = bytes.iter().position(|byte| *byte != 0).unwrap_or(0);
        bytes[start..].to_vec()
    };
    (trimmed(n), trimmed(e))
}

/// Who signs in at the provider.
#[derive(Debug, Clone)]
pub struct Person {
    pub email: String,
    pub subject: String,
    pub verified: bool,
}

impl Person {
    pub fn new(email: &str, subject: &str) -> Self {
        Self {
            email: email.to_string(),
            subject: subject.to_string(),
            verified: true,
        }
    }
}

/// How the next ID token departs from a good one: every way a token is
/// refused at the door.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Twist {
    #[default]
    None,
    /// Signed by a key nobody published, under a published key's id.
    OtherKey,
    /// `alg: none`, and no signature.
    AlgNone,
    /// HS256, with the published key's own bytes as the secret.
    Hs256,
    /// Another client's.
    Audience(String),
    /// Another issuer's.
    Issuer(String),
    /// Expired an hour ago.
    Expired,
    /// Issued an hour from now.
    IssuedLater,
    /// Another sign-in's nonce.
    Nonce(String),
    /// A key id the provider never published.
    UnknownKey,
    /// Shaped as Microsoft Entra ID's: no `email_verified`, and `xms_edov`
    /// saying whether the address's domain is verified.
    Entra { domain_verified: bool },
}

/// A code the provider gave, and what its token will say.
#[derive(Clone)]
struct Issued {
    person: Person,
    twist: Twist,
    nonce: String,
    client_id: String,
    redirect_uri: String,
    challenge: String,
    at: Option<DateTime<Utc>>,
}

struct Inner {
    keys: Vec<Key>,
    rotated: usize,
    codes: HashMap<String, Issued>,
    down: bool,
    keys_down: bool,
    /// A code taken again, which the standard forbids: so that a test proves
    /// the server's own guard rather than the provider's.
    codes_twice: bool,
    key_fetches: usize,
    /// Where its configuration says its token endpoint and keys are, when
    /// not on its own host: a provider that points the server inside.
    points_to: Option<String>,
}

/// The provider at `https://<host>`.
pub struct Fake {
    pub host: String,
    pub client_id: String,
    pub client_secret: String,
    rsa: bool,
    /// The walk's: a code it never gave, written `walk.<base64url JSON>` by
    /// the browser's stand-in from the request it intercepted, is taken too.
    walking: bool,
    inner: Mutex<Inner>,
}

impl Fake {
    /// A provider that signs with ES256.
    pub fn new(host: &str, client_id: &str, client_secret: &str) -> Arc<Self> {
        Self::made(host, client_id, client_secret, false)
    }

    /// A provider that signs with RS256.
    pub fn with_rsa(host: &str, client_id: &str, client_secret: &str) -> Arc<Self> {
        Self::made(host, client_id, client_secret, true)
    }

    /// The walk's provider (a debug build's `XLARGE_WALK_PROVIDER`): its
    /// browser half is the walk's, which cannot reach `authorize` in this
    /// process, so it writes the code itself — the person, and what the
    /// request it intercepted asked (`walk.<base64url JSON>`).
    pub fn for_the_walk(host: &str, client_id: &str, client_secret: &str) -> Arc<Self> {
        let mut fake = Self::made(host, client_id, client_secret, false);
        Arc::get_mut(&mut fake).expect("new").walking = true;
        fake
    }

    fn made(host: &str, client_id: &str, client_secret: &str, rsa: bool) -> Arc<Self> {
        let key = if rsa {
            Key::rsa("key-0")
        } else {
            Key::ec("key-0")
        };
        Arc::new(Self {
            host: host.to_string(),
            client_id: client_id.to_string(),
            client_secret: client_secret.to_string(),
            rsa,
            walking: false,
            inner: Mutex::new(Inner {
                keys: vec![key],
                rotated: 0,
                codes: HashMap::new(),
                down: false,
                keys_down: false,
                codes_twice: false,
                key_fetches: 0,
                points_to: None,
            }),
        })
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn issuer(&self) -> String {
        format!("https://{}", self.host)
    }

    /// A new key replaces the one it signed with.
    pub fn rotate(&self) {
        let mut inner = self.inner();
        inner.rotated += 1;
        let kid = format!("key-{}", inner.rotated);
        inner.keys = vec![if self.rsa {
            Key::rsa(&kid)
        } else {
            Key::ec(&kid)
        }];
    }

    /// The provider stops answering, or starts again.
    pub fn go_down(&self, down: bool) {
        self.inner().down = down;
    }

    /// Its keys stop being served, or start again; everything else answers.
    pub fn keys_go_down(&self, down: bool) {
        self.inner().keys_down = down;
    }

    /// It takes a code again, as no provider should.
    pub fn takes_codes_twice(&self) {
        self.inner().codes_twice = true;
    }

    /// Its configuration names this host for its token endpoint and keys.
    pub fn point_to(&self, host: &str) {
        self.inner().points_to = Some(host.to_string());
    }

    /// How many times its keys were asked for.
    pub fn key_fetches(&self) -> usize {
        self.inner().key_fetches
    }

    /// The browser at the authorization endpoint, signed in as `person`: the
    /// code and the `state` it is sent back with, after the address it is
    /// sent back to has been read from the request. The token the code is
    /// exchanged for departs from a good one by `twist`.
    pub fn authorize(&self, url: &str, person: Person, twist: Twist) -> Returned {
        self.authorize_at(url, person, twist, None)
    }

    /// The same, with the token issued at `at` rather than now.
    pub fn authorize_at(
        &self,
        url: &str,
        person: Person,
        twist: Twist,
        at: Option<DateTime<Utc>>,
    ) -> Returned {
        let url = reqwest::Url::parse(url).expect("the provider's address");
        let asked: HashMap<String, String> = url.query_pairs().into_owned().collect();
        let given = |name: &str| asked.get(name).cloned().unwrap_or_default();
        let code = super::random_text(16);
        self.inner().codes.insert(
            code.clone(),
            Issued {
                person,
                twist,
                nonce: given("nonce"),
                client_id: given("client_id"),
                redirect_uri: given("redirect_uri"),
                challenge: given("code_challenge"),
                at,
            },
        );
        Returned {
            code,
            state: given("state"),
            redirect_uri: given("redirect_uri"),
        }
    }

    /// An answer, for a call to this provider's host; `None` for any other.
    pub fn answer(&self, outgoing: &Outgoing) -> Option<Answer> {
        if outgoing.host != self.host {
            return None;
        }
        if self.inner().down {
            return Some(json(503, serde_json::json!({ "error": "down" })));
        }
        let url = reqwest::Url::parse(&outgoing.url).ok()?;
        let issuer = self.issuer();
        let elsewhere = self
            .inner()
            .points_to
            .clone()
            .map_or_else(|| issuer.clone(), |host| format!("https://{host}"));
        Some(match (outgoing.method, url.path()) {
            ("GET", "/.well-known/openid-configuration") => json(
                200,
                serde_json::json!({
                    "issuer": issuer,
                    "authorization_endpoint": format!("{issuer}/authorize"),
                    "token_endpoint": format!("{elsewhere}/token"),
                    "jwks_uri": format!("{elsewhere}/keys"),
                    "response_types_supported": ["code"],
                    "subject_types_supported": ["public"],
                    "id_token_signing_alg_values_supported": [if self.rsa { "RS256" } else { "ES256" }],
                    "code_challenge_methods_supported": ["S256"],
                    "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post"],
                }),
            ),
            ("GET", "/keys") => {
                let mut inner = self.inner();
                inner.key_fetches += 1;
                if inner.keys_down {
                    return Some(json(503, serde_json::json!({ "error": "down" })));
                }
                let keys: Vec<serde_json::Value> = inner.keys.iter().map(Key::published).collect();
                json(200, serde_json::json!({ "keys": keys }))
            }
            ("POST", "/token") => self.token(outgoing),
            _ => json(404, serde_json::json!({ "error": "not_found" })),
        })
    }

    /// The token endpoint: the client proved, the code spent once, the return
    /// address and the PKCE verifier the ones the code was given for.
    fn token(&self, outgoing: &Outgoing) -> Answer {
        let refused = |error: &str| json(400, serde_json::json!({ "error": error }));
        let form: HashMap<String, String> = reqwest::Url::parse(&format!(
            "https://form.invalid/?{}",
            String::from_utf8_lossy(&outgoing.body)
        ))
        .map(|url| url.query_pairs().into_owned().collect())
        .unwrap_or_default();
        let given = |name: &str| form.get(name).cloned().unwrap_or_default();
        let basic = outgoing
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
            .and_then(|(_, value)| value.strip_prefix("Basic "))
            .and_then(|encoded| {
                base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .ok()
            })
            .and_then(|pair| String::from_utf8(pair).ok());
        let (client_id, client_secret) = match basic {
            Some(pair) => {
                let (id, secret) = pair.split_once(':').unwrap_or_default();
                let decoded = |text: &str| {
                    reqwest::Url::parse(&format!("https://form.invalid/?v={text}"))
                        .ok()
                        .and_then(|url| url.query_pairs().next().map(|(_, v)| v.into_owned()))
                        .unwrap_or_default()
                };
                (decoded(id), decoded(secret))
            }
            None => (given("client_id"), given("client_secret")),
        };
        if client_id != self.client_id || client_secret != self.client_secret {
            return json(401, serde_json::json!({ "error": "invalid_client" }));
        }
        if given("grant_type") != "authorization_code" {
            return refused("unsupported_grant_type");
        }
        let code = given("code");
        let kept = {
            let mut inner = self.inner();
            if inner.codes_twice {
                inner.codes.get(&code).cloned()
            } else {
                inner.codes.remove(&code)
            }
        };
        let Some(issued) = kept.or_else(|| self.written_by_the_walk(&code)) else {
            return refused("invalid_grant");
        };
        let challenge = b64(Sha256::digest(given("code_verifier").as_bytes()));
        if issued.client_id != client_id
            || issued.redirect_uri != given("redirect_uri")
            || issued.challenge != challenge
        {
            return refused("invalid_grant");
        }
        let id_token = self.mint(&issued);
        json(
            200,
            serde_json::json!({
                "access_token": "an-access-token", "token_type": "Bearer",
                "expires_in": 3600, "id_token": id_token,
            }),
        )
    }

    /// A code the walk's browser stand-in wrote: `walk.` and base64url JSON
    /// of `email`, `sub`, and the request's `nonce`, `client_id`,
    /// `redirect_uri` and `code_challenge`.
    fn written_by_the_walk(&self, code: &str) -> Option<Issued> {
        if !self.walking {
            return None;
        }
        let json = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(code.strip_prefix("walk.")?)
            .ok()?;
        let written: serde_json::Value = serde_json::from_slice(&json).ok()?;
        let text = |name: &str| written.get(name)?.as_str().map(str::to_string);
        Some(Issued {
            person: Person::new(&text("email")?, &text("sub")?),
            twist: Twist::None,
            nonce: text("nonce")?,
            client_id: text("client_id")?,
            redirect_uri: text("redirect_uri")?,
            challenge: text("code_challenge")?,
            at: None,
        })
    }

    /// The ID token a code is exchanged for.
    fn mint(&self, issued: &Issued) -> String {
        let at = issued.at.unwrap_or_else(Utc::now).timestamp();
        let twist = &issued.twist;
        let issuer = match twist {
            Twist::Issuer(other) => other.clone(),
            _ => self.issuer(),
        };
        let audience = match twist {
            Twist::Audience(other) => other.clone(),
            _ => issued.client_id.clone(),
        };
        let nonce = match twist {
            Twist::Nonce(other) => other.clone(),
            _ => issued.nonce.clone(),
        };
        let (iat, exp) = match twist {
            Twist::Expired => (at - 7200, at - 3600),
            Twist::IssuedLater => (at + 3600, at + 7200),
            _ => (at, at + 3600),
        };
        let mut claims = serde_json::json!({
            "iss": issuer, "sub": issued.person.subject, "aud": audience,
            "exp": exp, "iat": iat, "nonce": nonce,
            "email": issued.person.email, "email_verified": issued.person.verified,
        });
        if let (Twist::Entra { domain_verified }, Some(fields)) = (twist, claims.as_object_mut()) {
            fields.remove("email_verified");
            fields.insert("xms_edov".into(), serde_json::json!(domain_verified));
        }
        let inner = self.inner();
        let key = &inner.keys[0];
        let (alg, kid) = match twist {
            Twist::AlgNone => ("none", key.kid.clone()),
            Twist::Hs256 => ("HS256", key.kid.clone()),
            Twist::UnknownKey => (key.algorithm(), "never-published".to_string()),
            _ => (key.algorithm(), key.kid.clone()),
        };
        let header = serde_json::json!({ "alg": alg, "kid": kid, "typ": "JWT" });
        let message = format!("{}.{}", b64(header.to_string()), b64(claims.to_string()));
        let signature = match twist {
            Twist::AlgNone => Vec::new(),
            Twist::Hs256 => {
                // The classic confusion: the published key used as a shared
                // secret.
                let secret = key.published().to_string();
                crate::egress::hmac_sha256(secret.as_bytes(), message.as_bytes()).to_vec()
            }
            Twist::OtherKey => {
                let other = if self.rsa {
                    Key::rsa(&key.kid)
                } else {
                    Key::ec(&key.kid)
                };
                other.sign(message.as_bytes())
            }
            _ => key.sign(message.as_bytes()),
        };
        format!("{message}.{}", b64(signature))
    }
}

/// Where the browser is sent back to, and with what.
#[derive(Debug, Clone)]
pub struct Returned {
    pub code: String,
    pub state: String,
    pub redirect_uri: String,
}

fn json(status: u16, body: serde_json::Value) -> Answer {
    Answer {
        status,
        body: body.to_string().into_bytes(),
    }
}
