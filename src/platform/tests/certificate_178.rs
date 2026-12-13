//! A workspace's PEM signing certificates (spec 178). Its own test binary,
//! because the sealing key is one per process.

use std::sync::LazyLock;

use base64::Engine;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use surrealdb::types::SurrealValue;
use xlarge_platform::activities::{self, Activity};
use xlarge_platform::certificate::{self, Store};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store as Files;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
use xlarge_platform::second_step::{self, Key};
use xlarge_platform::tenant::{self, NewTenant};

static KEY: LazyLock<Key> = LazyLock::new(Key::generate);

const PASSWORD: &str = "a long enough password";
/// A self-signed certificate and its key, made when the tests start: no key
/// is kept in the tree. Subject `CN=Acme Lab, O=Acme, C=TR`, valid from
/// 2026-11-14 to 2027-12-19, midnight UTC.
static LAB: LazyLock<(String, String)> = LazyLock::new(|| {
    use rcgen::{CertificateParams, DnType, KeyPair, date_time_ymd};
    let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).expect("a key");
    let mut params = CertificateParams::default();
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(DnType::CommonName, "Acme Lab");
    params
        .distinguished_name
        .push(DnType::OrganizationName, "Acme");
    params.distinguished_name.push(DnType::CountryName, "TR");
    params.not_before = date_time_ymd(2026, 11, 14);
    params.not_after = date_time_ymd(2027, 12, 19);
    let cert = params.self_signed(&key).expect("a certificate");
    (
        armour("CERTIFICATE", cert.der()),
        armour("PRIVATE KEY", &key.serialize_der()),
    )
});

fn armour(label: &str, der: &[u8]) -> String {
    let body = base64::engine::general_purpose::STANDARD.encode(der);
    let lines: Vec<&str> = body
        .as_bytes()
        .chunks(64)
        .map(|chunk| std::str::from_utf8(chunk).expect("base64 is ascii"))
        .collect();
    format!(
        "-----BEGIN {label}-----\n{}\n-----END {label}-----",
        lines.join("\n")
    )
}

/// One line from the middle of the generated key, to look for in the sealed row.
fn key_line() -> &'static str {
    LAB.1.lines().nth(1).expect("a key line")
}

struct Ready {
    handle: Handle,
    owner: Ctx,
    manager: Ctx,
    staff: Ctx,
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Sealed {
    sealed: String,
}

async fn ready() -> Result<Ready> {
    second_step::serve(second_step::Served {
        key: || Some(&*KEY),
        everybody: || false,
        issuer: || "XL".to_string(),
    });
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        NewTenant {
            key: "acme".into(),
            name: "Acme Laboratory".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    let files = Files::in_memory();
    let mut sessions = Vec::new();
    for (email, role) in [
        ("owner@acme.com", Role::Owner),
        ("manager@acme.com", Role::Manager),
        ("staff@acme.com", Role::Staff),
    ] {
        identity::create_user(
            &handle,
            NewUser {
                email: email.into(),
                name: email.into(),
                role,
                password: Some(PASSWORD.into()),
            },
        )
        .await?;
        let grant = identity::sign_in(&handle, email, PASSWORD).await?;
        sessions.push(Ctx::open(&db, &files, "acme", &grant.token).await?);
    }
    let staff = sessions.pop().expect("staff");
    let manager = sessions.pop().expect("manager");
    let owner = sessions.pop().expect("owner");
    Ok(Ready {
        handle,
        owner,
        manager,
        staff,
    })
}

fn pem() -> String {
    format!("{}\n{}", LAB.0, LAB.1)
}

fn at(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .expect("a time")
        .with_timezone(&Utc)
}

fn open_ones(groups: &activities::Groups) -> Vec<&Activity> {
    groups
        .overdue
        .iter()
        .chain(groups.today.iter())
        .chain(groups.planned.iter())
        .collect()
}

/// PEM is kept, the private key is sealed, the list shows subject, issuer and
/// expiry, and the owner's to-do is due thirty days before that expiry.
/// PKCS#12 is refused. A manager cannot store one.
#[tokio::test]
async fn a_pem_certificate_is_sealed_and_reminded_thirty_days_before_expiry() -> Result<()> {
    let ready = ready().await?;
    let stored = certificate::store(
        &ready.owner,
        Store {
            label: Some("Lab seal".into()),
            pem: pem(),
        },
    )
    .await?;
    assert_eq!(stored.label, "Lab seal");
    assert_eq!(stored.subject, "CN=Acme Lab, O=Acme, C=TR");
    assert_eq!(stored.issuer, "CN=Acme Lab, O=Acme, C=TR");
    assert_eq!(stored.not_before, at("2026-11-14T00:00:00Z"));
    assert_eq!(stored.not_after, at("2027-12-19T00:00:00Z"));

    let listed = certificate::list(&ready.staff, &Page::default()).await?;
    assert_eq!(listed.rows, vec![stored.clone()]);

    let refused = certificate::store(
        &ready.manager,
        Store {
            label: Some("Lab seal".into()),
            pem: pem(),
        },
    )
    .await
    .expect_err("a manager does not store a signing certificate");
    assert_eq!(refused.code, "certificate.not_owner");

    let p12 = "-----BEGIN PKCS12-----\nMIIJ\n-----END PKCS12-----".to_string();
    let only = certificate::store(
        &ready.owner,
        Store {
            label: Some("Packed".into()),
            pem: p12,
        },
    )
    .await
    .expect_err("pkcs12 is not read");
    assert_eq!(only.code, "certificate.pem_only");

    let garbage = certificate::store(
        &ready.owner,
        Store {
            label: None,
            pem: "not a certificate".into(),
        },
    )
    .await
    .expect_err("words are not a certificate");
    assert_eq!(garbage.code, "certificate.unreadable");

    let still = certificate::list(&ready.owner, &Page::default()).await?;
    assert_eq!(still.rows.len(), 1, "a refusal stores nothing");

    let mut response = ready
        .handle
        .conn()
        .query("SELECT sealed FROM signing_certificate_secret")
        .await
        .expect("the secret");
    let rows: Vec<Sealed> = response.take(0).expect("rows");
    assert_eq!(rows.len(), 1);
    assert!(
        !rows[0].sealed.contains("PRIVATE KEY") && !rows[0].sealed.contains(key_line()),
        "the sealed row holds the key in the clear"
    );
    let opened = second_step::key()
        .expect("the key")
        .open(&rows[0].sealed)
        .expect("opened");
    let text = String::from_utf8(opened).expect("pem");
    assert!(text.contains(concat!("BEGIN ", "PRIVATE KEY")));
    assert!(text.contains(key_line()));

    let owner_id = ready.owner.actor().to_string();
    let owners = activities::mine(&ready.owner).await?;
    let reminder = open_ones(&owners)
        .into_iter()
        .find(|activity| activity.record_id.as_deref() == Some(stored.id.as_str()))
        .expect("the reminder");
    assert_eq!(reminder.type_code, "todo");
    assert_eq!(reminder.assignee, owner_id);
    assert_eq!(reminder.due_on, "2027-11-19");
    assert_eq!(
        reminder.summary,
        "Renew signing certificate Lab seal before 2027-12-19"
    );
    assert_eq!(
        reminder.record_table.as_deref(),
        Some("signing_certificate")
    );
    let staff = activities::mine(&ready.staff).await?;
    assert!(
        open_ones(&staff)
            .iter()
            .all(|activity| activity.record_id.as_deref() != Some(stored.id.as_str()))
    );
    assert!(xlarge_platform::surql::PRIVATE.contains(&"signing_certificate_secret"));
    assert!(!xlarge_platform::surql::PRIVATE.contains(&"signing_certificate"));
    assert!(xlarge_platform::door::KEPT_OUT.contains(&"signing_certificate_secret"));
    Ok(())
}
