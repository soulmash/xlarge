//! Every rule this module promises (spec 122), with a test that tries to break
//! it: a ready text's placeholders checked against its kind's when it is
//! saved, filled from the record through its module's door, one nothing
//! fills left as written and named; and one workspace's never another's.

use xlarge_module_content_templates::model::{Filling, TextFilter, Writing};
use xlarge_module_content_templates::texts;
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::tenant;

async fn workspace(db: &Db, key: &str) -> Result<Handle> {
    tenant::create(
        db,
        tenant::NewTenant {
            key: key.into(),
            name: key.into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    for module in ["content_templates", "partners"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_content_templates::migrate(&handle).await?;
    Ok(handle)
}

async fn signed_in(db: &Db, handle: &Handle, key: &str, email: &str, role: Role) -> Result<Ctx> {
    identity::create_user(
        handle,
        NewUser {
            email: email.into(),
            name: email.into(),
            role,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(handle, email, "a long enough password").await?;
    Ctx::open(db, &Store::in_memory(), key, &grant.token).await
}

fn refused_with(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

fn a_text(kind: &str, body: &str) -> Writing {
    Writing {
        id: None,
        version: None,
        title: Some("Greeting".into()),
        category: Some("Letters".into()),
        language: Some("en".into()),
        kind: Some(kind.into()),
        subject: None,
        body: Some(body.into()),
    }
}

// invariant 55
// invariant 57
#[tokio::test]
async fn a_ready_text_is_checked_when_saved_and_filled_from_its_record() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    refused_with(
        texts::write(
            &mia,
            a_text("partner", "Dear {partner.name}, invoice {invoice.number}"),
        )
        .await,
        "content_templates.no_such_placeholder",
    );
    refused_with(
        texts::write(&mia, a_text("planet", "Hello")).await,
        "content_templates.no_such_kind",
    );
    let greeting = texts::write(
        &mia,
        a_text(
            "partner",
            "Dear {partner.name} ({partner.code}), as of {today}.",
        ),
    )
    .await?;
    assert!(!greeting.archived, "a new text is in use");
    let partner = xlarge_module_partners::actions::create(
        &handle,
        serde_json::from_value(serde_json::json!({ "name": "Acme Kimya", "kind": "customer" }))
            .expect("a partner"),
    )
    .await?;
    let filled = texts::fill(
        &mia,
        Filling {
            text: greeting.id.clone(),
            about: Some(partner.id.clone()),
        },
    )
    .await?;
    assert_eq!(
        filled.text,
        format!("Dear Acme Kimya ({}), as of 14.10.2026.", partner.code)
    );
    assert!(filled.missing.is_empty());
    // A record that is not there fills nothing of its own, and says which.
    let empty = texts::fill(
        &mia,
        Filling {
            text: greeting.id.clone(),
            about: Some("nothing".into()),
        },
    )
    .await?;
    assert_eq!(
        empty.text,
        "Dear {partner.name} ({partner.code}), as of 14.10.2026."
    );
    assert_eq!(empty.missing, ["partner.name", "partner.code"]);
    // Changed at the version read, its placeholders checked again; found by
    // a word in another case.
    refused_with(
        texts::write(
            &mia,
            Writing {
                id: Some(greeting.id.clone()),
                version: Some(greeting.version),
                title: None,
                category: None,
                language: None,
                kind: None,
                subject: None,
                body: Some("{quote.code}".into()),
            },
        )
        .await,
        "content_templates.no_such_placeholder",
    );
    let found = texts::texts(
        &handle,
        TextFilter {
            kind: Some("partner".into()),
            language: None,
            query: Some("GREETING".into()),
        },
    )
    .await?;
    assert_eq!(found.len(), 1);
    let archived = texts::archive(&mia, &greeting.id, greeting.version, true).await?;
    assert!(archived.archived);
    assert!(
        texts::texts(&handle, TextFilter::default())
            .await?
            .is_empty()
    );
    Ok(())
}

// A mail template is a ready text with a subject (spec 178): both are checked
// against the kind's placeholders and both are filled from the record, in the
// text's own language.
#[tokio::test]
async fn a_mail_template_s_subject_and_body_are_checked_and_filled() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-11-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let partner = xlarge_module_partners::actions::create(
        &handle,
        serde_json::from_value(serde_json::json!({ "name": "Acme Kimya", "kind": "customer" }))
            .expect("a partner"),
    )
    .await?;
    refused_with(
        texts::write(
            &mia,
            Writing {
                subject: Some("{invoice.number}".into()),
                ..a_text("partner", "Dear {partner.name}")
            },
        )
        .await,
        "content_templates.no_such_placeholder",
    );
    let mail = texts::write(
        &mia,
        Writing {
            subject: Some("Your account {partner.code}, as of {today}".into()),
            language: Some("de".into()),
            ..a_text("partner", "Dear {partner.name}, as of {today}.")
        },
    )
    .await?;
    assert_eq!(
        mail.subject.as_deref(),
        Some("Your account {partner.code}, as of {today}")
    );
    assert_eq!(mail.language, "de");
    let filled = texts::fill(
        &mia,
        Filling {
            text: mail.id.clone(),
            about: Some(partner.id.clone()),
        },
    )
    .await?;
    assert_eq!(
        filled.subject.as_deref(),
        Some(format!("Your account {}, as of 14.11.2026", partner.code).as_str())
    );
    assert_eq!(filled.text, "Dear Acme Kimya, as of 14.11.2026.");
    let listed = texts::texts(
        &handle,
        TextFilter {
            kind: Some("partner".into()),
            language: Some("de".into()),
            query: None,
        },
    )
    .await?;
    assert_eq!(listed.len(), 1);
    assert!(listed[0].subject.is_some());
    Ok(())
}

// invariant 32
// invariant 35
#[tokio::test]
async fn one_workspace_s_ready_texts_are_another_s_never() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let made = texts::write(&mia, a_text("partner", "Dear {partner.name}")).await?;
    let other = workspace(&db, "globex").await?;
    let stranger = signed_in(&db, &other, "globex", "sam@example.com", Role::Owner).await?;
    assert!(
        texts::texts(&other, TextFilter::default())
            .await?
            .is_empty()
    );
    refused_with(
        texts::fill(
            &stranger,
            Filling {
                text: made.id,
                about: None,
            },
        )
        .await,
        "content_templates.no_such_text",
    );
    Ok(())
}
