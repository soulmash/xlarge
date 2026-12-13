//! Outbound e-mail: sign-in codes and invitations, over the SMTP server the
//! operator names.
//!
//! Two settings, both the operator's: `XLARGE_SMTP_URL` — the server, as
//! `smtps://user:password@smtp.example.com:465` or `smtp://…:587?tls=required`
//! — and `XLARGE_MAIL_FROM`, the address mail comes from. With either unset
//! nothing is sent and the product works as before: a sign-in code is handed
//! out by `xlarge-server admin user code`.
//!
//! The URL carries the mail account's password, so a container is given it as
//! a file, `XLARGE_SMTP_URL_FILE`, never as a variable of its own: those are
//! shown by `docker inspect` to whoever may run it (the hosted server's rules,
//! 2026-09-29), as the database password is (`XLARGE_DB_PASS_FILE`).
//!
//! What is sent is a person's own code to their own address. The address is
//! never written to a log.

use std::sync::OnceLock;

use lettre::message::Mailbox;
use lettre::message::header::ContentType;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use crate::error::{AppError, Result};

/// The SMTP server, as a URL.
pub const SMTP_URL: &str = "XLARGE_SMTP_URL";
/// A file holding that URL, for a container.
pub const SMTP_URL_FILE: &str = "XLARGE_SMTP_URL_FILE";
/// The address mail comes from.
pub const FROM: &str = "XLARGE_MAIL_FROM";

/// A mail server and the address mail comes from: the one the operator names,
/// or one a workspace's owner entered (spec 076, `mail_server.rs`).
pub struct Mailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

/// How a connection to a mail server is encrypted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    /// Encrypted from the first byte, usually port 465.
    Tls,
    /// Plain at first, then encrypted before anything is said, usually 587;
    /// a server that cannot encrypt is not spoken to.
    StartTls,
    /// Never encrypted: a relay on the operator's own network, with no
    /// account, since a password would cross it in the clear.
    None,
}

/// A mail server a workspace's owner entered: where it is, how to reach it,
/// the account and its password, and the address mail comes from.
pub struct Entered<'a> {
    pub host: &'a str,
    pub port: u16,
    pub security: Security,
    pub account: Option<(&'a str, &'a str)>,
    pub from: &'a str,
}

impl Mailer {
    /// A mailer for a server an owner entered. A password is never sent
    /// unencrypted; the address must be one.
    pub fn entered(server: &Entered<'_>) -> Result<Self> {
        signed_in(server, false)
    }

    /// The same, signing in with XOAUTH2 (spec 178, B45): the secret is an
    /// access token, not a password. Lettre already speaks the mechanism.
    /// A token is not sent in the clear either, except to this machine, which
    /// is how a test proves the line without a certificate.
    pub fn xoauth2(server: &Entered<'_>) -> Result<Self> {
        signed_in(server, true)
    }
}

/// The initial response XOAUTH2 sends, base64 as SMTP carries it. The test
/// reads this back off the line the fake server took.
pub fn xoauth2_initial(account: &str, access_token: &str) -> String {
    use base64::Engine;
    let raw = format!("user={account}\x01auth=Bearer {access_token}\x01\x01");
    base64::engine::general_purpose::STANDARD.encode(raw)
}

pub(crate) fn this_machine(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1")
}

fn signed_in(server: &Entered<'_>, xoauth2: bool) -> Result<Mailer> {
    use lettre::transport::smtp::authentication::{Credentials, Mechanism};
    let from: Mailbox = server
        .from
        .parse()
        .map_err(|_| AppError::new("field.not_an_email").on_field("from"))?;
    let clear = server.security == Security::None && server.account.is_some();
    if clear && !(xoauth2 && this_machine(server.host)) {
        return Err(AppError::new("mail.server_in_the_clear").on_field("security"));
    }
    let builder = match server.security {
        Security::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(server.host),
        Security::StartTls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(server.host),
        Security::None => Ok(AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(
            server.host,
        )),
    }
    .map_err(|_| AppError::new("mail.server_bad_host").on_field("host"))?;
    let mut builder = builder
        .port(server.port)
        .timeout(Some(std::time::Duration::from_secs(20)));
    if let Some((account, secret)) = server.account {
        builder = builder.credentials(Credentials::new(account.to_string(), secret.to_string()));
        if xoauth2 {
            builder = builder.authentication(vec![Mechanism::Xoauth2]);
        }
    } else if xoauth2 {
        return Err(AppError::new("mail.server_bad_account").on_field("account"));
    }
    Ok(Mailer {
        transport: builder.build(),
        from,
    })
}

static MAILER: OnceLock<Option<Mailer>> = OnceLock::new();

/// The domain every workspace lives under, on a server that serves many.
static WORKSPACES_UNDER: OnceLock<String> = OnceLock::new();

/// Say, once at start, that this server serves many workspaces under one
/// domain: an invitation then names the invited person's own workspace's
/// address, `acme.lab.example`, rather than the one `XLARGE_PUBLIC_URL` names
/// for the whole server, where no workspace answers (ADR 0026; the phase-3
/// audit).
pub fn serve_workspaces_under(domain: &str) {
    let _ = WORKSPACES_UNDER.set(domain.to_string());
}

/// Where a person of this workspace goes to sign in, as a letter says it.
pub fn address_of(tenant: &crate::db::TenantId) -> Option<String> {
    let public = std::env::var("XLARGE_PUBLIC_URL").ok();
    address_for(
        public.as_deref(),
        WORKSPACES_UNDER.get().map(String::as_str),
        tenant,
    )
}

/// `address_of`, told what the server was told. The scheme is the public
/// address's, `https` when there is none; the host is the workspace's.
fn address_for(
    public: Option<&str>,
    under: Option<&str>,
    tenant: &crate::db::TenantId,
) -> Option<String> {
    let public = public.map(str::trim).filter(|address| !address.is_empty());
    match under {
        Some(domain) => {
            let scheme = public
                .and_then(|address| address.split_once("://"))
                .map_or("https", |(scheme, _)| scheme);
            Some(format!(
                "{scheme}://{}.{domain}",
                tenant.as_str().replace('_', "-")
            ))
        }
        None => public.map(str::to_string),
    }
}

/// The SMTP server's URL: given in the environment, or read from the file the
/// environment names, never both. A file with nothing in it is no server,
/// which is what a stack with no mail account is given; a file that cannot be
/// read, or both at once, is said once in the log and sends nothing.
fn smtp_url(given: Option<String>, file: Option<String>) -> Option<String> {
    let given = given.filter(|url| !url.trim().is_empty());
    let file = file.filter(|path| !path.trim().is_empty());
    match (given, file) {
        (Some(_), Some(_)) => {
            tracing::error!(
                variable = SMTP_URL_FILE,
                "the SMTP server is given both in the environment and in a file; nothing will be sent"
            );
            None
        }
        (Some(url), None) => Some(url),
        (None, Some(path)) => match std::fs::read_to_string(path.trim()) {
            Ok(text) => Some(text.trim().to_string()).filter(|url| !url.is_empty()),
            Err(_) => {
                tracing::error!(
                    variable = SMTP_URL_FILE,
                    "the file naming the SMTP server could not be read; nothing will be sent"
                );
                None
            }
        },
        (None, None) => None,
    }
}

/// The mail server the operator names, if any: it comes before any a
/// workspace entered.
pub(crate) fn mailer() -> Option<&'static Mailer> {
    MAILER
        .get_or_init(|| {
            let url = smtp_url(std::env::var(SMTP_URL).ok(), std::env::var(SMTP_URL_FILE).ok())?;
            let from = match std::env::var(FROM).ok().map(|from| from.parse::<Mailbox>()) {
                Some(Ok(from)) => from,
                _ => {
                    tracing::error!(
                        variable = FROM,
                        "an SMTP server is set but not the address mail comes from; nothing will be sent"
                    );
                    return None;
                }
            };
            // A password over a line nobody encrypts is a password anybody on
            // the way reads, and every sign-in code with it: plain `smtp://`
            // with credentials is refused unless it asks for TLS.
            let url = url.trim();
            if sends_a_password_in_the_clear(url) {
                tracing::error!(
                    variable = SMTP_URL,
                    "an smtp:// server with a password and no ?tls=required would send it in the clear; nothing will be sent"
                );
                return None;
            }
            match AsyncSmtpTransport::<Tokio1Executor>::from_url(url) {
                Ok(builder) => Some(Mailer {
                    transport: builder.build(),
                    from,
                }),
                Err(err) => {
                    // The URL may carry a password, so only that it failed.
                    let _ = err;
                    tracing::error!(
                        variable = SMTP_URL,
                        "the SMTP server could not be read; nothing will be sent"
                    );
                    None
                }
            }
        })
        .as_ref()
}

/// Whether a mail server URL would send its password unencrypted: plain
/// `smtp://`, credentials in it, and no `?tls=required`.
pub fn sends_a_password_in_the_clear(url: &str) -> bool {
    url.starts_with("smtp://") && url.contains('@') && !url.contains("tls=required")
}

/// Whether the operator named a mail server for this server.
pub fn configured() -> bool {
    mailer().is_some()
}

/// Whether this server serves many workspaces under one domain: the hosted
/// service, whose mail server is the operator's alone (spec 076).
pub fn serves_many() -> bool {
    WORKSPACES_UNDER.get().is_some()
}

/// Send one plain-text message. A refusal from the mail server is an error
/// the caller logs; it never reaches the person at the door, who is told the
/// same thing whether or not their address exists.
pub async fn send(to: &str, subject: &str, body: String) -> Result<()> {
    send_through(None, to, subject, body).await
}

/// `send`, through the mail server given — a workspace's own — else the one
/// this server names.
pub(crate) async fn send_through(
    through: Option<&Mailer>,
    to: &str,
    subject: &str,
    body: String,
) -> Result<()> {
    let Some(mailer) = through.or(mailer()) else {
        return Err(AppError::internal("mail.not_configured"));
    };
    let to: Mailbox = to
        .parse()
        .map_err(|_| AppError::new("field.not_an_email").on_field("email"))?;
    let message = Message::builder()
        .from(mailer.from.clone())
        .to(to)
        .subject(subject)
        .header(ContentType::TEXT_PLAIN)
        .body(body)
        .map_err(|_| AppError::internal("mail.not_built"))?;
    mailer.transport.send(message).await.map_err(|err| {
        // Its kind and the server's code, never its text: a refusal names the
        // recipient, and the address is not written to the log.
        tracing::error!(
            permanent = err.is_permanent(),
            transient = err.is_transient(),
            status = err.status().map(|code| code.to_string()),
            "the mail server did not take a message"
        );
        AppError::internal("mail.not_sent")
    })?;
    tracing::info!("a message was handed to the mail server");
    Ok(())
}

/// One mail as it is handed to a mail server from the outbox (spec 076).
#[derive(Debug, Clone)]
pub struct Letter {
    /// The name it comes from: the workspace's, and on the hosted service the
    /// product's after it ("Acme Laboratory · Yerly XL"). The address is the
    /// server's (`XLARGE_MAIL_FROM`).
    pub from_name: String,
    /// Where an answer goes: the workspace's own address, when it gave one.
    pub reply_to: Option<String>,
    pub to: String,
    pub subject: String,
    pub body: String,
    pub files: Vec<Enclosed>,
}

/// A file a mail carries.
#[derive(Debug, Clone)]
pub struct Enclosed {
    pub name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Why a mail waits when its mail server would not sign the account in.
pub const NOT_SIGNED_IN: &str = "mail.not_signed_in";

/// What a mail server answered (spec 076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Taken: it is the mail server's now.
    Taken,
    /// Not now: the server is down or busy, or said so with a 4xx. Tried
    /// again later.
    Later(String),
    /// Never: refused for good with a 5xx; `recipient` when it was the address
    /// that cannot receive (550, 551, 553), which holds the address back.
    Never { recipient: bool, why: String },
}

/// Hand one letter to a mail server — the one given, else the one this
/// server names — and say how it went. The address is never written to a log.
pub(crate) async fn deliver(through: Option<&Mailer>, letter: &Letter) -> Answer {
    use lettre::message::{Attachment, MultiPart, SinglePart};
    let Some(mailer) = through.or(mailer()) else {
        return Answer::Later("mail.not_configured".into());
    };
    let Ok(to) = letter.to.parse::<Mailbox>() else {
        return Answer::Never {
            recipient: true,
            why: "mail.not_an_address".into(),
        };
    };
    let from = Mailbox::new(Some(letter.from_name.clone()), mailer.from.email.clone());
    let mut builder = Message::builder()
        .from(from)
        .to(to)
        .subject(letter.subject.clone());
    if let Some(reply) = letter
        .reply_to
        .as_deref()
        .and_then(|reply| reply.parse::<Mailbox>().ok())
    {
        builder = builder.reply_to(reply);
    }
    let text = SinglePart::plain(letter.body.clone());
    let built = if letter.files.is_empty() {
        builder.singlepart(text)
    } else {
        let mut parts = MultiPart::mixed().singlepart(text);
        for file in &letter.files {
            let kind = ContentType::parse(&file.content_type).unwrap_or_else(|_| {
                ContentType::parse("application/octet-stream").expect("a type")
            });
            parts =
                parts.singlepart(Attachment::new(file.name.clone()).body(file.bytes.clone(), kind));
        }
        builder.multipart(parts)
    };
    let Ok(message) = built else {
        return Answer::Never {
            recipient: false,
            why: "mail.not_built".into(),
        };
    };
    match mailer.transport.send(message).await {
        Ok(_) => Answer::Taken,
        Err(err) => {
            let status = err
                .status()
                .map(|code| code.to_string())
                .unwrap_or_default();
            tracing::warn!(
                permanent = err.is_permanent(),
                status = status.as_str(),
                "the mail server did not take a message from the outbox"
            );
            if matches!(status.as_str(), "530" | "534" | "535" | "538") {
                // The server would not sign the account in: every mail would
                // be refused the same way, and none of them is to blame. They
                // wait on the ladder for the owner to correct the account.
                Answer::Later(format!("{NOT_SIGNED_IN} {status}"))
            } else if err.is_permanent() {
                Answer::Never {
                    recipient: matches!(status.as_str(), "550" | "551" | "553"),
                    why: format!("mail.refused {status}"),
                }
            } else {
                Answer::Later(if status.is_empty() {
                    "mail.unreachable".into()
                } else {
                    format!("mail.not_now {status}")
                })
            }
        }
    }
}

/// Send in the background, so the answer at the door takes as long for an
/// address that exists as for one that does not.
pub fn send_later(to: String, subject: String, body: String) {
    tokio::spawn(async move {
        if let Err(err) = send(&to, &subject, body).await {
            tracing::error!(code = err.code, "a message was not sent");
        }
    });
}

#[cfg(test)]
mod tests {
    /// The mail server is given in the environment or in a file, never both,
    /// and a file with nothing in it is no server (the hosted server's
    /// rules: a container is given secrets as files).
    #[test]
    fn the_mail_server_comes_from_the_environment_or_a_file_never_both() {
        let dir = std::env::temp_dir().join(format!("xlarge-smtp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let file = dir.join("smtp_url");
        std::fs::write(&file, "smtps://user:secret@smtp.example.com:465\n").expect("written");
        let path = Some(file.to_string_lossy().to_string());
        assert_eq!(
            super::smtp_url(None, path.clone()).as_deref(),
            Some("smtps://user:secret@smtp.example.com:465")
        );
        assert_eq!(
            super::smtp_url(Some("smtp://relay:25".into()), None).as_deref(),
            Some("smtp://relay:25")
        );
        assert_eq!(
            super::smtp_url(Some("smtp://relay:25".into()), path.clone()),
            None
        );
        std::fs::write(&file, "\n").expect("written");
        assert_eq!(
            super::smtp_url(None, path),
            None,
            "an empty file is no server"
        );
        assert_eq!(
            super::smtp_url(
                None,
                Some(dir.join("nowhere").to_string_lossy().to_string())
            ),
            None
        );
        assert_eq!(super::smtp_url(Some("  ".into()), Some("".into())), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On a server that serves many workspaces, an invitation names the
    /// workspace's own address; on a server for one, the public one.
    #[test]
    fn an_invitation_names_the_workspaces_own_address() {
        let acme_back = crate::db::TenantId::parse("acme_back").expect("a key");
        assert_eq!(
            super::address_for(
                Some("http://lab.example:3001"),
                Some("lab.example"),
                &acme_back
            )
            .as_deref(),
            Some("http://acme-back.lab.example")
        );
        assert_eq!(
            super::address_for(None, Some("lab.example"), &acme_back).as_deref(),
            Some("https://acme-back.lab.example")
        );
        assert_eq!(
            super::address_for(Some(" https://lab.example "), None, &acme_back).as_deref(),
            Some("https://lab.example")
        );
        assert_eq!(super::address_for(Some(" "), None, &acme_back), None);
    }

    use super::*;

    #[test]
    fn a_password_is_never_sent_to_a_mail_server_in_the_clear() {
        assert!(sends_a_password_in_the_clear(
            "smtp://lab:secret@mail.example.com:587"
        ));
        assert!(!sends_a_password_in_the_clear(
            "smtp://lab:secret@mail.example.com:587?tls=required"
        ));
        assert!(!sends_a_password_in_the_clear(
            "smtps://lab:secret@mail.example.com:465"
        ));
        assert!(!sends_a_password_in_the_clear("smtp://127.0.0.1:2525"));
    }

    #[test]
    fn an_access_token_is_not_sent_in_the_clear() {
        let entered = Entered {
            host: "smtp.gmail.com",
            port: 587,
            security: Security::None,
            account: Some(("lab@acme.example", "token")),
            from: "lab@acme.example",
        };
        let refused = match Mailer::xoauth2(&entered) {
            Err(err) => err,
            Ok(_) => panic!("a token would have crossed in the clear"),
        };
        assert_eq!(refused.code, "mail.server_in_the_clear");
        assert!(
            Mailer::xoauth2(&Entered {
                host: "127.0.0.1",
                ..entered
            })
            .is_ok()
        );
    }
}
