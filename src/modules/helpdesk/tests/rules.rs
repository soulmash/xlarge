//! Every rule this module promises (spec 121), with a test that tries to break
//! it: a ticket from the portal answered, an internal note the portal never
//! shows, solved, reopened by the customer within the days, closed; another
//! customer's ticket not there for them; an article drafted, published once,
//! found by a word in another case and pointed to; and one workspace's never
//! another's.

use xlarge_module_helpdesk::desk;
use xlarge_module_helpdesk::model::{
    ArticleFilter, ArticleWriting, Assigning, At, Linking, Moving, NewTicket, PortalOpening,
    PortalWriting, Replying, SettingsChange, TicketFilter,
};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::{AppError, Result};
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::page::Page;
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
    for module in ["helpdesk", "partners"] {
        xlarge_platform::entitlement::grant(db, key, module, None, None).await?;
    }
    let handle = db.tenant(&TenantId::parse(key)?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_partners::migrate(&handle).await?;
    xlarge_module_helpdesk::migrate(&handle).await?;
    xlarge_module_helpdesk::seed(&handle).await?;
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

async fn a_customer(handle: &Handle, name: &str) -> Result<String> {
    Ok(xlarge_module_partners::actions::create(
        handle,
        serde_json::from_value(serde_json::json!({ "name": name, "kind": "customer" }))
            .expect("a partner"),
    )
    .await?
    .id)
}

/// A portal session for a customer, as their link opens one.
async fn through_the_portal(db: &Db, handle: &Handle, partner: &str) -> Result<Ctx> {
    let (token, _) = identity::open_portal_session(handle, partner).await?;
    Ctx::open(db, &Store::in_memory(), "acme", &token).await
}

fn refused_with(found: Result<impl std::fmt::Debug>, code: &str) {
    match found {
        Err(err) => assert_eq!(err.code, code, "{err:?}"),
        Ok(answer) => panic!("expected {code}, got {answer:?}"),
    }
}

async fn on(db: &Db, day: &str) -> Db {
    db.clone()
        .with_clock(Clock::fixed(&format!("{day}T09:00:00Z")).expect("an instant"))
}

// invariant 1084
// invariant 1088
// invariant 1096
// invariant 1121
#[tokio::test]
async fn a_ticket_from_the_portal_is_answered_solved_reopened_and_closed() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let acme = a_customer(&handle, "Acme Kimya").await?;
    let other = a_customer(&handle, "Globex").await?;
    let customer = through_the_portal(&db, &handle, &acme).await?;

    let opened = desk::portal_open(
        &customer,
        PortalOpening {
            title: "The pump does not start".into(),
            body: "Since this morning".into(),
        },
    )
    .await?;
    assert!(
        opened.row.code.starts_with("DST-2026-"),
        "{}",
        opened.row.code
    );
    assert_eq!(
        (opened.row.state.as_str(), opened.row.priority.as_str()),
        ("open", "normal")
    );
    assert!(opened.row.settled_on.is_none());
    assert_eq!(opened.row.due_on, "2026-10-16");
    let id = opened.row.id.clone();

    // The staff answer, and write a note of their own.
    desk::reply(
        &mia,
        Replying {
            id: id.clone(),
            body: "We will call you".into(),
            internal: false,
            file: None,
        },
    )
    .await?;
    let noted = desk::reply(
        &mia,
        Replying {
            id: id.clone(),
            body: "Their contract ends in March".into(),
            internal: true,
            file: None,
        },
    )
    .await?;
    assert_eq!(noted.messages.len(), 3);
    let seen = desk::portal_ticket(&customer, &id).await?;
    assert_eq!(seen.messages.len(), 2);
    let text = serde_json::to_string(&seen).expect("text");
    assert!(
        !text.contains("March"),
        "the portal shows the internal note: {text}"
    );
    assert!(
        !text.contains("mia@example.com"),
        "the portal names who: {text}"
    );
    // A message only on a ticket there is.
    refused_with(
        desk::reply(
            &mia,
            Replying {
                id: "nothing".into(),
                body: "Hello".into(),
                internal: false,
                file: None,
            },
        )
        .await,
        "helpdesk.no_such_ticket",
    );

    // Solved at the version read, the day stamped; a move read before refused.
    let solved = desk::move_to(
        &mia,
        Moving {
            id: id.clone(),
            version: noted.row.version,
            to: "solved".into(),
        },
    )
    .await?;
    assert_eq!(solved.row.settled_on.as_deref(), Some("2026-10-14"));
    refused_with(
        desk::move_to(
            &mia,
            Moving {
                id: id.clone(),
                version: noted.row.version,
                to: "closed".into(),
            },
        )
        .await,
        "helpdesk.stale",
    );
    // The customer reopens it within the days, and writes again.
    let reopened = desk::portal_reopen(
        &customer,
        At {
            id: id.clone(),
            version: solved.row.version,
        },
    )
    .await?;
    assert_eq!(reopened.row.state, "open");
    desk::portal_write(
        &customer,
        PortalWriting {
            id: id.clone(),
            body: "It stopped again".into(),
        },
    )
    .await?;
    let now = desk::ticket(&mia, &id).await?;
    let solved = desk::move_to(
        &mia,
        Moving {
            id: id.clone(),
            version: now.row.version,
            to: "solved".into(),
        },
    )
    .await?;
    let closed = desk::move_to(
        &mia,
        Moving {
            id: id.clone(),
            version: solved.row.version,
            to: "closed".into(),
        },
    )
    .await?;
    assert_eq!(closed.row.state, "closed");
    assert_eq!(closed.row.settled_on.as_deref(), Some("2026-10-14"));
    // Fifteen days on, too late to reopen.
    let later = on(&db, "2026-10-29").await;
    let (token, _) = identity::open_portal_session(&handle, &acme).await?;
    let customer_later = Ctx::open(&later, &Store::in_memory(), "acme", &token).await?;
    refused_with(
        desk::portal_reopen(
            &customer_later,
            At {
                id: id.clone(),
                version: closed.row.version,
            },
        )
        .await,
        "helpdesk.reopen_too_late",
    );
    let staff_answer = desk::reply(
        &mia,
        Replying {
            id: id.clone(),
            body: "The ticket stays closed while we investigate".into(),
            internal: false,
            file: None,
        },
    )
    .await?;
    assert_eq!(staff_answer.row.state, "closed");
    assert_eq!(staff_answer.row.version, closed.row.version);
    let written = desk::portal_write(
        &customer_later,
        PortalWriting {
            id: id.clone(),
            body: "The pump has stopped again".into(),
        },
    )
    .await?;
    assert_eq!(written.row.state, "open");
    assert_eq!(written.row.settled_on, None);
    assert_eq!(written.row.version, closed.row.version + 1);

    // Another customer does not see it, nor write on it.
    let globex = through_the_portal(&db, &handle, &other).await?;
    assert!(
        desk::portal_tickets(&globex, &Page::default())
            .await?
            .rows
            .is_empty()
    );
    refused_with(
        desk::portal_ticket(&globex, &id).await,
        "helpdesk.no_such_ticket",
    );
    refused_with(
        desk::portal_write(
            &globex,
            PortalWriting {
                id: id.clone(),
                body: "Mine?".into(),
            },
        )
        .await,
        "helpdesk.no_such_ticket",
    );
    // And a person of the workspace is no customer.
    refused_with(
        desk::portal_tickets(&mia, &Page::default()).await,
        "portal.only_for_a_customer",
    );
    Ok(())
}

// invariant 497
// invariant 499
// invariant 520
#[tokio::test]
async fn an_article_is_drafted_published_once_found_and_pointed_to() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let drafted = desk::write_article(
        &mia,
        ArticleWriting {
            id: None,
            version: None,
            title: Some("Restarting the pump".into()),
            category: Some("Pumps".into()),
            // turkish-on-purpose: a tag with the dotted capital I, which the search folds.
            tags: Some("pump, İşletme".into()),
            body: Some("Turn it off, wait a minute.".into()),
        },
    )
    .await?;
    assert!(drafted.published_body.is_none(), "a new article is a draft");
    let published = desk::publish(
        &mia,
        At {
            id: drafted.id.clone(),
            version: drafted.version,
        },
    )
    .await?;
    assert_eq!(
        (published.revision, published.published_body.as_deref()),
        (1, Some("Turn it off, wait a minute."))
    );
    // Published again as it is: nothing changes.
    let again = desk::publish(
        &mia,
        At {
            id: drafted.id.clone(),
            version: published.version,
        },
    )
    .await?;
    assert_eq!((again.revision, again.version), (1, published.version));
    // The draft edited keeps what was published.
    let edited = desk::write_article(
        &mia,
        ArticleWriting {
            id: Some(drafted.id.clone()),
            version: Some(published.version),
            title: None,
            category: None,
            tags: None,
            body: Some("Check the fuse first.".into()),
        },
    )
    .await?;
    assert_eq!(
        edited.published_body.as_deref(),
        Some("Turn it off, wait a minute.")
    );
    assert_eq!(edited.title, "Restarting the pump");
    // Found by a word in another case, the Turkish I's folded.
    // turkish-on-purpose: the tag typed with the dotless and the dotted I.
    for word in ["PUMP", "işletme", "IŞLETME", "RESTARTING"] {
        let found = desk::articles(
            &handle,
            ArticleFilter {
                query: Some(word.into()),
                ..ArticleFilter::default()
            },
            false,
        )
        .await?;
        assert_eq!(found.rows.len(), 1, "{word}");
    }
    // Pointed to from a ticket, once however often.
    let acme = a_customer(&handle, "Acme Kimya").await?;
    let ticket = desk::create(
        &mia,
        NewTicket {
            partner: acme,
            title: "Pump".into(),
            priority: Some("urgent".into()),
            body: None,
        },
    )
    .await?;
    let linked = desk::link_article(
        &mia,
        Linking {
            id: ticket.row.id.clone(),
            version: ticket.row.version,
            article: drafted.id.clone(),
        },
    )
    .await?;
    let twice = desk::link_article(
        &mia,
        Linking {
            id: ticket.row.id.clone(),
            version: linked.row.version,
            article: drafted.id.clone(),
        },
    )
    .await?;
    assert_eq!(twice.linked.len(), 1);
    assert_eq!(twice.linked[0].title, "Restarting the pump");
    Ok(())
}

// invariant 531
// invariant 535
// invariant 1109
#[tokio::test]
async fn one_workspace_s_tickets_and_articles_are_another_s_never() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let acme = a_customer(&handle, "Acme Kimya").await?;
    let ticket = desk::create(
        &mia,
        NewTicket {
            partner: acme,
            title: "Pump".into(),
            priority: None,
            body: Some("It stops".into()),
        },
    )
    .await?;
    let article = desk::write_article(
        &mia,
        ArticleWriting {
            id: None,
            version: None,
            title: Some("Pumps".into()),
            category: None,
            tags: None,
            body: Some("Text".into()),
        },
    )
    .await?;
    let other = workspace(&db, "globex").await?;
    let stranger = signed_in(&db, &other, "globex", "sam@example.com", Role::Owner).await?;
    refused_with(
        desk::ticket(&stranger, &ticket.row.id).await,
        "helpdesk.no_such_ticket",
    );
    assert!(
        desk::tickets(&stranger, TicketFilter::default())
            .await?
            .rows
            .is_empty()
    );
    refused_with(
        desk::article_row(&other, &article.id).await,
        "helpdesk.no_such_article",
    );
    assert!(
        desk::articles(&other, ArticleFilter::default(), false)
            .await?
            .rows
            .is_empty()
    );
    Ok(())
}

/// The portal finds a published title, not a draft renamed and not republished.
#[tokio::test]
async fn the_portal_searches_the_published_title() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let owner = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    desk::set_settings(
        &owner,
        SettingsChange {
            portal_articles: Some(true),
            ..SettingsChange::default()
        },
    )
    .await?;
    let drafted = desk::write_article(
        &owner,
        ArticleWriting {
            id: None,
            version: None,
            title: Some("Restarting the pump".into()),
            category: Some("Secret category".into()),
            tags: Some("secret-tag".into()),
            body: Some("Turn it off, wait a minute.".into()),
        },
    )
    .await?;
    let published = desk::publish(
        &owner,
        At {
            id: drafted.id.clone(),
            version: drafted.version,
        },
    )
    .await?;
    desk::write_article(
        &owner,
        ArticleWriting {
            id: Some(drafted.id.clone()),
            version: Some(published.version),
            title: Some("Secret draft name".into()),
            category: None,
            tags: None,
            body: None,
        },
    )
    .await?;
    let customer = a_customer(&handle, "Acme Kimya").await?;
    let portal = through_the_portal(&db, &handle, &customer).await?;
    let hidden = desk::portal_articles(
        &portal,
        ArticleFilter {
            query: Some("secret".into()),
            ..ArticleFilter::default()
        },
    )
    .await?;
    assert!(hidden.rows.is_empty(), "{hidden:?}");
    let found = desk::portal_articles(
        &portal,
        ArticleFilter {
            query: Some("restarting".into()),
            ..ArticleFilter::default()
        },
    )
    .await?;
    assert_eq!(found.rows.len(), 1);
    assert_eq!(found.rows[0].title, "Restarting the pump");
    let staff = desk::articles(
        &handle,
        ArticleFilter {
            query: Some("secret".into()),
            ..ArticleFilter::default()
        },
        false,
    )
    .await?;
    assert_eq!(
        staff.rows.len(),
        1,
        "the draft title is still the staff search"
    );
    Ok(())
}

/// The hours on the settings screen are the hours a new ticket is due by.
/// Urgent stays four hours, which is still today, until the owner sets them.
#[tokio::test]
async fn the_owner_sets_the_hours_a_ticket_is_due_by() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let owner = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    let acme = a_customer(&handle, "Acme Kimya").await?;
    let urgent = desk::create(
        &owner,
        NewTicket {
            partner: acme.clone(),
            title: "The pump is down".into(),
            priority: Some("urgent".into()),
            body: None,
        },
    )
    .await?;
    assert_eq!(urgent.row.due_on, "2026-10-14");
    let saved = desk::set_settings(
        &owner,
        SettingsChange {
            hours_urgent: Some(48),
            ..SettingsChange::default()
        },
    )
    .await?;
    assert_eq!(saved.hours_urgent, 48);
    let later = desk::create(
        &owner,
        NewTicket {
            partner: acme,
            title: "The pump is still down".into(),
            priority: Some("urgent".into()),
            body: None,
        },
    )
    .await?;
    assert_eq!(later.row.due_on, "2026-10-16");
    refused_with(
        desk::set_settings(
            &owner,
            SettingsChange {
                version: saved.version,
                hours_normal: Some(0),
                ..SettingsChange::default()
            },
        )
        .await,
        "helpdesk.bad_hours",
    );
    assert_eq!(desk::settings(&handle).await?.hours_normal, 48);
    Ok(())
}

/// A message is never rewritten. An erasure may replace the body with its
/// label. The other columns are readonly, so a rewrite that also flips one
/// is refused before the keep event.
#[tokio::test]
async fn a_message_is_kept_except_when_it_is_erased() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let acme = a_customer(&handle, "Acme Kimya").await?;
    let customer = through_the_portal(&db, &handle, &acme).await?;
    let opened = desk::portal_open(
        &customer,
        PortalOpening {
            title: "The pump does not start".into(),
            body: "Since this morning".into(),
        },
    )
    .await?;
    let message = opened.messages[0].id.clone();
    let rewritten = handle
        .conn()
        .query("UPDATE type::record('ticket_message', $id) SET body = 'A different story'")
        .bind(("id", message.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from);
    refused_with(rewritten, "helpdesk.kept");
    let erased = handle
        .conn()
        .query("UPDATE type::record('ticket_message', $id) SET body = 'Erased #7'")
        .bind(("id", message.clone()))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from);
    assert!(erased.is_ok(), "{erased:?}");
    let sneaked = handle
        .conn()
        .query("UPDATE type::record('ticket_message', $id) SET body = 'Erased #8', internal = true")
        .bind(("id", message))
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from);
    refused_with(sneaked, "db.readonly");
    let seen = desk::ticket(
        &signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?,
        &opened.row.id,
    )
    .await?;
    assert_eq!(seen.messages[0].body, "Erased #7");
    assert!(!seen.messages[0].internal);
    Ok(())
}

/// The ticket is already numbered when the bell fails. The caller is given
/// that ticket, so a retry is not how they learn it opened.
#[tokio::test]
async fn a_failed_bell_still_returns_the_ticket() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let owner = signed_in(&db, &handle, "acme", "olga@example.com", Role::Owner).await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    let acme = a_customer(&handle, "Acme Kimya").await?;
    let customer = through_the_portal(&db, &handle, &acme).await?;
    handle
        .conn()
        .query(
            "DEFINE FIELD OVERWRITE code ON notification TYPE string ASSERT string::len($value) = 0;",
        )
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)?;
    let opened = desk::portal_open(
        &customer,
        PortalOpening {
            title: "The pump does not start".into(),
            body: "Since this morning".into(),
        },
    )
    .await?;
    assert!(opened.row.code.starts_with("DST-"), "{}", opened.row.code);
    let given = desk::assign(
        &owner,
        Assigning {
            id: opened.row.id.clone(),
            version: opened.row.version,
            assignee: Some(mia.actor().to_string()),
        },
    )
    .await?;
    assert_eq!(given.row.assignee.as_deref(), Some(mia.actor()));
    let written = desk::portal_write(
        &customer,
        PortalWriting {
            id: opened.row.id.clone(),
            body: "It stopped again".into(),
        },
    )
    .await?;
    assert_eq!(written.messages.len(), 2);
    assert_eq!(
        desk::portal_tickets(&customer, &Page::default())
            .await?
            .rows
            .len(),
        1
    );
    Ok(())
}

/// Two hundred is not the end: the ticket after it is still the customer's.
#[tokio::test]
async fn the_portal_reaches_the_ticket_past_two_hundred() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let acme = a_customer(&handle, "Acme Kimya").await?;
    handle
        .conn()
        .query(
            "FOR $n IN 0..=200 {
                 CREATE ticket SET code = type::string($n),
                     partner = type::record('partner', $partner),
                     title = 'Ticket ' + type::string($n),
                     due_on = '2026-12-01';
             };",
        )
        .bind(("partner", acme.clone()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let portal = through_the_portal(&db, &handle, &acme).await?;
    let mut cursor = None;
    let mut titles = Vec::new();
    for _ in 0..6 {
        let page = desk::portal_tickets(
            &portal,
            &Page {
                cursor: cursor.clone(),
                limit: Some(50),
                query: None,
            },
        )
        .await?;
        titles.extend(page.rows.into_iter().map(|row| row.title));
        match page.next_cursor {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    titles.sort();
    let mut expected: Vec<String> = (0..=200).map(|n| format!("Ticket {n}")).collect();
    expected.sort();
    assert_eq!(titles, expected);
    Ok(())
}

/// A page of the knowledge base is not every article, bodies and all.
#[tokio::test]
async fn articles_stop_at_the_page() -> Result<()> {
    let db = Db::in_memory().await?;
    let handle = workspace(&db, "acme").await?;
    let mia = signed_in(&db, &handle, "acme", "mia@example.com", Role::Manager).await?;
    for title in ["Alpha", "Bravo", "Charlie"] {
        desk::write_article(
            &mia,
            ArticleWriting {
                id: None,
                version: None,
                title: Some(title.into()),
                category: None,
                tags: None,
                body: Some(format!("The long text of {title}")),
            },
        )
        .await?;
    }
    let first = desk::articles(
        &handle,
        ArticleFilter {
            query: None,
            cursor: None,
            limit: Some(2),
        },
        false,
    )
    .await?;
    assert_eq!(first.rows.len(), 2);
    let second = desk::articles(
        &handle,
        ArticleFilter {
            query: None,
            cursor: first.next_cursor,
            limit: Some(2),
        },
        false,
    )
    .await?;
    assert_eq!(second.rows.len(), 1);
    assert!(second.next_cursor.is_none());
    let mut titles: Vec<String> = first
        .rows
        .iter()
        .chain(second.rows.iter())
        .map(|article| article.title.clone())
        .collect();
    titles.sort();
    assert_eq!(titles, ["Alpha", "Bravo", "Charlie"]);
    Ok(())
}

#[tokio::test]
async fn one_keyed_portal_open_makes_one_dst_number() -> Result<()> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed("2026-10-14T09:00:00Z").expect("an instant"));
    let handle = workspace(&db, "acme").await?;
    let acme = a_customer(&handle, "Acme Kimya").await?;
    let customer = through_the_portal(&db, &handle, &acme).await?;
    let mut registry = xlarge_platform::registry::Registry::new();
    registry.add(xlarge_module_helpdesk::actions::definitions())?;
    registry.about(xlarge_module_helpdesk::actions::SUBJECTS)?;
    let input = serde_json::json!({
        "title": "The pump does not start",
        "body": "Since this morning"
    });
    let first = xlarge_platform::once::call(
        &registry,
        &customer,
        "helpdesk.portal_open",
        input.clone(),
        Some("one-ticket-form"),
    )
    .await?;
    let second = xlarge_platform::once::call(
        &registry,
        &customer,
        "helpdesk.portal_open",
        input,
        Some("one-ticket-form"),
    )
    .await?;
    assert_eq!(second["id"], first["id"]);
    assert_eq!(second["repeated"], true);
    assert!(
        first["code"]
            .as_str()
            .is_some_and(|code| code.starts_with("DST-")),
        "{first}"
    );
    let mut response = handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM ticket")
        .await?;
    let tickets: Vec<String> = response.take(0)?;
    assert_eq!(
        tickets.len(),
        1,
        "the repeated submit writes no second ticket"
    );
    Ok(())
}
