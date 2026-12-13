//! An opening's mail address (spec 178). A message to it, read by the
//! platform's incoming mail, becomes an applicant and the file on it is
//! their CV. A reply on the applicant is queued back to the sender.
//! Closing the opening takes the address away.

use std::sync::{Arc, LazyLock};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use xlarge_module_recruitment::hiring;
use xlarge_module_recruitment::model::{At, NewOpening};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::incoming::{self, OpeningMail};
use xlarge_platform::second_step::{self, Key};
use xlarge_platform::tenant;

static KEY: LazyLock<Key> = LazyLock::new(Key::generate);

fn seal() -> Option<&'static Key> {
    Some(&KEY)
}

async fn workspace(db: &Db) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["recruitment", "employees", "departments"] {
        xlarge_platform::entitlement::grant(db, "acme", module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_departments::migrate(&handle).await?;
    xlarge_module_employees::migrate(&handle).await?;
    xlarge_module_employees::seed(&handle).await?;
    xlarge_module_recruitment::migrate(&handle).await?;
    xlarge_module_recruitment::seed(&handle).await?;
    Ok(handle)
}

async fn manager(db: &Db, handle: &Handle) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: "mia@example.com".into(),
            name: "Mia".into(),
            role: Role::Manager,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(handle, "mia@example.com", "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), "acme", &grant.token).await
}

fn wire() {
    incoming::land_openings_with(Arc::new(|ctx, mail: OpeningMail| {
        Box::pin(async move { xlarge_module_recruitment::mail::land(&ctx, mail).await })
    }));
}

fn application(from: &str, to: &str, id: &str) -> String {
    format!(
        "From: {from}\r\nTo: {to}\r\nSubject: Application\r\nMessage-ID: <{id}>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=bound\r\n\r\n--bound\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nI would like the job.\r\n--bound\r\nContent-Type: application/pdf; name=\"cv.pdf\"\r\nContent-Disposition: attachment; filename=\"cv.pdf\"\r\n\r\nCV-BYTES-178\r\n--bound--\r\n"
    )
}

/// Speaks just enough IMAP to hand over one message, once per connection.
async fn a_mailbox(message: String) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("an address").port();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let message = message.clone();
            tokio::spawn(async move {
                speak(socket, &message).await;
            });
        }
    });
    port
}

async fn speak(mut socket: tokio::net::TcpStream, message: &str) {
    let _ = socket.write_all(b"* OK IMAP4rev1 Service Ready\r\n").await;
    let mut carry = String::new();
    for _ in 0..32 {
        let mut chunk = [0_u8; 1024];
        let Ok(n) = socket.read(&mut chunk).await else {
            return;
        };
        if n == 0 {
            return;
        }
        carry.push_str(&String::from_utf8_lossy(&chunk[..n]));
        while let Some(end) = carry.find("\r\n") {
            let line = carry[..end].to_string();
            carry = carry[end + 2..].to_string();
            let upper = line.to_ascii_uppercase();
            let tag = line.split_whitespace().next().unwrap_or("A");
            if upper.contains(" LOGIN ") {
                let _ = socket
                    .write_all(format!("{tag} OK LOGIN completed\r\n").as_bytes())
                    .await;
            } else if upper.contains(" SELECT ") {
                let body = format!(
                    "* FLAGS (\\Seen)\r\n* 1 EXISTS\r\n* 0 RECENT\r\n* OK [UIDVALIDITY 1] UIDs valid\r\n* OK [UIDNEXT 2] Predicted next UID\r\n{tag} OK [READ-WRITE] SELECT completed\r\n"
                );
                let _ = socket.write_all(body.as_bytes()).await;
            } else if upper.contains(" FETCH ") {
                let len = message.len();
                let response = format!(
                    "* 1 FETCH (RFC822.SIZE {len} BODY[] {{{len}}}\r\n{message} FLAGS (\\Seen))\r\n"
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket
                    .write_all(format!("{tag} OK FETCH completed\r\n").as_bytes())
                    .await;
            } else if upper.contains(" LOGOUT ") {
                let _ = socket
                    .write_all(format!("* BYE\r\n{tag} OK LOGOUT completed\r\n").as_bytes())
                    .await;
                return;
            } else {
                let _ = socket.write_all(format!("{tag} OK\r\n").as_bytes()).await;
            }
        }
    }
}

#[tokio::test]
async fn a_mail_to_an_opening_becomes_an_applicant_and_a_reply_goes_back() -> Result<()> {
    second_step::serve(second_step::Served {
        key: seal,
        everybody: || false,
        issuer: || "XL".to_string(),
    });
    wire();
    let db = Db::in_memory().await?;
    let handle = workspace(&db).await?;
    let mia = manager(&db, &handle).await?;
    let opening = hiring::create_opening(
        &mia,
        NewOpening {
            title: "Laboratory technician".into(),
            department: None,
            position: None,
            sought: 1,
            description: None,
        },
    )
    .await?;
    let local = opening.row.alias.clone().expect("the opening's address");
    assert_eq!(local, opening.row.code.to_ascii_lowercase());
    assert_eq!(opening.alias_address.as_deref(), Some(local.as_str()));

    let mut aliases = handle
        .conn()
        .query("SELECT local, target, record FROM mail_alias")
        .await
        .map_err(AppError::from)?;
    let aliases: Vec<serde_json::Value> = aliases.take(0).map_err(AppError::from)?;
    assert_eq!(aliases.len(), 1, "{aliases:?}");
    assert_eq!(aliases[0]["local"], local);
    assert_eq!(aliases[0]["target"], "opening");
    assert_eq!(aliases[0]["record"], opening.row.id);

    let port = a_mailbox(application(
        "Ada Lovelace <ada@example.com>",
        &format!("{local}@acme.test"),
        "apply-1@example.com",
    ))
    .await;
    incoming::allow_inside(&format!("127.0.0.1:{port}"))?;
    incoming::set(
        mia.handle(),
        incoming::BoxSetting {
            host: "127.0.0.1".into(),
            port: serde_json::json!(port),
            security: "none".into(),
            account: "inbox@acme.test".into(),
            password: Some("a mailbox password".into()),
            auth: None,
            folder: Some("INBOX".into()),
            version: None,
        },
    )
    .await?;
    let shown = hiring::opening(&mia, &opening.row.id, None).await?;
    assert_eq!(
        shown.alias_address.as_deref(),
        Some(format!("{local}@acme.test").as_str())
    );

    let fetched = incoming::fetch(&mia).await?;
    assert_eq!(fetched.landed, 1, "{fetched:?}");
    assert_eq!(fetched.unmatched, 0);
    let again = hiring::opening(&mia, &opening.row.id, None).await?;
    assert_eq!(again.applicants.len(), 1, "{again:?}");
    let applicant = &again.applicants[0];
    assert_eq!(applicant.name, "Ada Lovelace");
    assert_eq!(applicant.email.as_deref(), Some("ada@example.com"));
    assert_eq!(
        applicant.notes.as_deref(),
        Some("Application\n\nI would like the job.")
    );
    let cv = applicant.cv.clone().expect("the CV");
    let file = xlarge_platform::files::get(mia.handle(), &cv).await?;
    assert_eq!(file.name, "cv.pdf");
    assert_eq!(
        file.about.as_deref(),
        Some(format!("applicant:{id}", id = applicant.id).as_str())
    );
    let bytes = mia.files().get(&file.key).await?;
    assert!(
        bytes
            .windows(b"CV-BYTES-178".len())
            .any(|window| window == b"CV-BYTES-178"),
        "the CV bytes were not kept: {bytes:?}"
    );

    let replied = xlarge_module_recruitment::mail::reply(
        &mia,
        xlarge_module_recruitment::model::Replying {
            id: applicant.id.clone(),
            body: "Please come in on Tuesday at 10.".into(),
        },
    )
    .await?;
    assert!(replied.may_reply);
    assert_eq!(replied.replies.len(), 1);
    assert_eq!(
        replied.replies[0].body.as_deref(),
        Some("Please come in on Tuesday at 10.")
    );
    let mut queued = handle
        .conn()
        .query("SELECT kind, address, subject, body, state FROM mail")
        .await
        .map_err(AppError::from)?;
    let queued: Vec<serde_json::Value> = queued.take(0).map_err(AppError::from)?;
    assert_eq!(queued.len(), 1, "{queued:?}");
    assert_eq!(queued[0]["kind"], "recruitment.reply");
    assert_eq!(queued[0]["address"], "ada@example.com");
    assert_eq!(queued[0]["state"], "waiting");
    assert_eq!(queued[0]["body"], "Please come in on Tuesday at 10.");
    let subject = queued[0]["subject"].as_str().unwrap_or("");
    assert!(subject.contains("Laboratory technician"), "{subject}");

    hiring::close_opening(
        &mia,
        At {
            id: opening.row.id.clone(),
            version: shown.row.version,
        },
    )
    .await?;
    let mut left = handle
        .conn()
        .query("SELECT local FROM mail_alias")
        .await
        .map_err(AppError::from)?;
    let left: Vec<serde_json::Value> = left.take(0).map_err(AppError::from)?;
    assert!(left.is_empty(), "the address stayed: {left:?}");
    let closed = hiring::opening(&mia, &opening.row.id, None).await?;
    assert!(closed.alias_address.is_none());
    Ok(())
}
