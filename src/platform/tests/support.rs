//! Writing to the team (spec 036): a conversation is its writer's and the
//! team's alone, only the console answers, an answer rings the writer's bell,
//! the team never reads an address, and an account deleted takes its
//! conversations with it.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::support;
use xlarge_platform::tenant::{self, NewTenant};

/// A console account, as the console names one: a ULID.
const ACCOUNT: &str = "01M49S2PS95KNXM04Y0S5J8QFB";

struct Workspace {
    db: Db,
    owner: Ctx,
    staff: Ctx,
}

async fn workspace() -> Result<Workspace> {
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        NewTenant {
            key: "acme".into(),
            name: "Acme".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    for (email, name, role) in [
        ("owner@example.com", "Owner", Role::Owner),
        ("ayse@example.com", "Ayse", Role::Staff),
    ] {
        identity::create_user(
            &handle,
            NewUser {
                email: email.into(),
                name: name.into(),
                role,
                password: Some("a long enough password".into()),
            },
        )
        .await?;
    }
    let signed = |email: &'static str| {
        let db = db.clone();
        let handle = handle.clone();
        async move {
            let grant = identity::sign_in(&handle, email, "a long enough password").await?;
            Ctx::open(&db, &Store::in_memory(), "acme", &grant.token).await
        }
    };
    Ok(Workspace {
        owner: signed("owner@example.com").await?,
        staff: signed("ayse@example.com").await?,
        db,
    })
}

async fn console(db: &Db) -> Result<Ctx> {
    Ctx::system(db, &Store::in_memory(), "acme")
        .await?
        .acting_for("console", ACCOUNT)
}

#[tokio::test]
async fn a_conversation_is_its_writer_s_and_the_team_s_alone() -> Result<()> {
    let w = workspace().await?;
    let id = support::write(
        &w.staff,
        "  The invoice will not print.  ",
        Some("invoice.invoices"),
        None,
    )
    .await?;
    let mine = support::mine(w.staff.handle(), w.staff.actor()).await?;
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].state, "open");
    assert_eq!(mine[0].last.as_deref(), Some("The invoice will not print."));
    assert_eq!(mine[0].screen.as_deref(), Some("invoice.invoices"));

    // Nobody else in the workspace reads it, the owner included, or writes
    // into it; both are told there is no such conversation.
    assert!(
        support::mine(w.owner.handle(), w.owner.actor())
            .await?
            .is_empty()
    );
    let hidden = support::one(w.owner.handle(), w.owner.actor(), &id)
        .await
        .unwrap_err();
    assert_eq!(hidden.code, "support.not_found");
    let barged = support::write(&w.owner, "me too", None, Some(&id))
        .await
        .unwrap_err();
    assert_eq!(barged.code, "support.not_found");

    // And nobody in it answers for the team; an agent does not write to it.
    let posing = support::reply(&w.owner, &id, "Fixed.").await.unwrap_err();
    assert_eq!(posing.code, "support.team_only");
    let agent = support::write(&w.staff.as_an_agent(), "on her behalf", None, None)
        .await
        .unwrap_err();
    assert_eq!(agent.code, "support.person_only");
    for empty in ["", "   "] {
        let refused = support::write(&w.staff, empty, None, None)
            .await
            .unwrap_err();
        assert_eq!(
            (refused.code.as_str(), refused.field.as_deref()),
            ("support.empty", Some("text"))
        );
    }
    let long = "x".repeat(support::LONGEST + 1);
    assert_eq!(
        support::write(&w.staff, &long, None, None)
            .await
            .unwrap_err()
            .code,
        "support.too_long"
    );
    Ok(())
}

#[tokio::test]
async fn the_team_answers_and_the_writer_s_bell_rings() -> Result<()> {
    let w = workspace().await?;
    let id = support::write(&w.staff, "How do I add a tax rate?", None, None).await?;
    assert_eq!(support::waiting(w.staff.handle()).await?, 1);

    let team = console(&w.db).await?;
    support::reply(&team, &id, "From Tax rates, press New.").await?;
    let read = support::one(w.staff.handle(), w.staff.actor(), &id).await?;
    assert_eq!(read.state, "answered");
    let said: Vec<(&str, &str)> = read
        .messages
        .iter()
        .map(|m| (m.side.as_str(), m.text.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            ("person", "How do I add a tax rate?"),
            ("team", "From Tax rates, press New."),
        ]
    );
    assert_eq!(support::waiting(w.staff.handle()).await?, 0);
    let bell =
        xlarge_platform::notify::unread(w.staff.handle(), w.staff.actor(), Role::Staff).await?;
    assert!(bell.iter().any(|n| n.code == "support.replied"), "{bell:?}");

    // Writing again waits for the team again.
    support::write(
        &w.staff,
        "Thank you, and the rate for food?",
        None,
        Some(&id),
    )
    .await?;
    assert_eq!(
        support::one(w.staff.handle(), w.staff.actor(), &id)
            .await?
            .state,
        "open"
    );

    // The team reads the writer by name and role, and never their address.
    let for_team = support::for_the_team(w.staff.handle(), Some("open")).await?;
    assert_eq!(for_team.len(), 1);
    assert_eq!(
        (for_team[0].name.as_str(), for_team[0].role.as_str()),
        ("Ayse", "staff")
    );
    assert_eq!(for_team[0].messages.len(), 3);
    let shown = serde_json::to_string(&for_team).expect("as JSON");
    assert!(!shown.contains("ayse@example.com"), "{shown}");
    assert!(
        support::for_the_team(w.staff.handle(), Some("answered"))
            .await?
            .is_empty()
    );
    Ok(())
}

#[tokio::test]
async fn an_account_deleted_takes_its_conversations_with_it() -> Result<()> {
    let w = workspace().await?;
    let id = support::write(&w.staff, "Please call me.", None, None).await?;
    support::reply(&console(&w.db).await?, &id, "We will.").await?;
    support::write(&w.owner, "The owner's own question.", None, None).await?;

    identity::delete_account(w.staff.handle(), w.staff.actor()).await?;
    let mut response = w
        .owner
        .handle()
        .conn()
        .query(
            "RETURN [count(SELECT id FROM support_thread), count(SELECT id FROM support_message)]",
        )
        .await?;
    let counted: Vec<i64> = response.take(0)?;
    assert_eq!(counted, [1, 1], "only the owner's own is left");
    Ok(())
}

/// The writer and the team on one conversation at once, eight each: every
/// message lands, and the thread's row, written with each, keeps them in one
/// order (ADR 0014's write-skew rule; the race is the in-memory engine's here
/// and surrealkv's in `just rehearse crowd`).
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn the_writer_and_the_team_writing_at_once_all_land() -> Result<()> {
    let w = workspace().await?;
    let id = support::write(&w.staff, "First.", None, None).await?;
    let team = console(&w.db).await?;
    let mut writing = tokio::task::JoinSet::new();
    for n in 0..8 {
        let staff = w.staff.clone();
        let team = team.clone();
        let id = id.clone();
        writing.spawn(async move {
            support::write(&staff, &format!("person {n}"), None, Some(&id)).await?;
            support::reply(&team, &id, &format!("team {n}")).await
        });
    }
    while let Some(done) = writing.join_next().await {
        done.expect("a writer ran")?;
    }
    let read = support::one(w.staff.handle(), w.staff.actor(), &id).await?;
    assert_eq!(read.messages.len(), 17);
    let last = read.messages.last().expect("a message");
    let state = if last.side == "team" {
        "answered"
    } else {
        "open"
    };
    assert_eq!(read.state, state, "the state says who wrote last");
    Ok(())
}
