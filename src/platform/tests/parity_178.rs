//! Reactions, a mailing list, and a recycle rule (spec 178, reactions widened
//! by spec 195). One emoji per person per emoji, every member receives a post,
//! and a nightly rule archives or deletes rows older than a number of days.
//! A dry run writes nothing.

use chrono::{DateTime, Duration, Utc};
use surrealdb::types::SurrealValue;
use xlarge_platform::clock::Clock;
use xlarge_platform::company;
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::mail_group;
use xlarge_platform::recycle::{self, NewRule};
use xlarge_platform::talk;
use xlarge_platform::tenant::{self, NewTenant};

struct Workspace {
    db: Db,
    handle: Handle,
    ayse: String,
    mehmet: String,
    zeynep: String,
}

async fn workspace(at: &str) -> Result<Workspace> {
    let db = Db::in_memory()
        .await?
        .with_clock(Clock::fixed(at).expect("an instant"));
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
    let mut ids = Vec::new();
    for (email, name) in [
        ("ayse@example.com", "Ayse Kaya"),
        ("mehmet@example.com", "Mehmet Demir"),
        ("zeynep@example.com", "Zeynep Ak"),
    ] {
        let user = identity::create_user(
            &handle,
            NewUser {
                email: email.into(),
                name: name.into(),
                role: Role::Staff,
                password: Some("a long enough password".into()),
            },
        )
        .await?;
        ids.push(user.id);
    }
    let zeynep = ids.pop().unwrap_or_default();
    let mehmet = ids.pop().unwrap_or_default();
    let ayse = ids.pop().unwrap_or_default();
    Ok(Workspace {
        db,
        handle,
        ayse,
        mehmet,
        zeynep,
    })
}

#[tokio::test]
async fn one_emoji_per_person_is_counted_and_a_repeat_clears_it() -> Result<()> {
    let w = workspace("2026-10-14T05:00:00Z").await?;
    let channel = talk::create_channel(&w.handle, &w.ayse, "Operations", None, "team").await?;
    talk::join(&w.handle, &channel.id, &w.mehmet).await?;
    let written =
        talk::write_channel(&w.handle, &w.ayse, &channel.id, "The truck left.", &[]).await?;
    let message = written.said.id;

    let refused = talk::react(&w.handle, &channel.id, &message, &w.zeynep, "wave")
        .await
        .unwrap_err();
    assert_eq!(refused.code, "talk.channel_not_a_member");

    let hers = talk::react(&w.handle, &channel.id, &message, &w.ayse, "wave").await?;
    assert_eq!(hers.mine, vec!["wave".to_string()]);
    assert_eq!(hers.counts.len(), 1);
    assert_eq!(hers.counts[0].count, 1);

    let both = talk::react(&w.handle, &channel.id, &message, &w.mehmet, "wave").await?;
    assert_eq!(both.counts.len(), 1);
    assert_eq!(both.counts[0].emoji, "wave");
    assert_eq!(both.counts[0].count, 2);
    assert_eq!(both.mine, vec!["wave".to_string()]);

    let cleared = talk::react(&w.handle, &channel.id, &message, &w.ayse, "wave").await?;
    assert!(cleared.mine.is_empty());
    assert_eq!(cleared.counts.len(), 1);
    assert_eq!(cleared.counts[0].count, 1);

    // A second emoji stays beside the first. The database refuses a second
    // row of the same person and the same emoji.
    let kept = talk::react(&w.handle, &channel.id, &message, &w.mehmet, "star").await?;
    assert_eq!(kept.mine, vec!["star".to_string(), "wave".to_string()]);
    assert_eq!(kept.counts.len(), 2);
    assert_eq!(kept.counts[0].emoji, "star");
    assert_eq!(kept.counts[0].count, 1);
    assert_eq!(kept.counts[1].emoji, "wave");
    assert_eq!(kept.counts[1].count, 1);
    match w
        .handle
        .guarded(
            "CREATE channel_reaction SET
                 message = type::record('channel_message', $message),
                 person = type::record('app_user', $person),
                 emoji = 'wave';",
        )
        .bind("message", message.clone())
        .bind("person", w.mehmet.clone())
        .run()
        .await
    {
        Err(err) => assert_eq!(err.code, "db.duplicate"),
        Ok(_) => panic!("a second wave for the same person was kept"),
    }

    let other = talk::create_channel(&w.handle, &w.ayse, "Elsewhere", None, "team").await?;
    let elsewhere =
        talk::write_channel(&w.handle, &w.ayse, &other.id, "Not this one.", &[]).await?;
    let wrong = talk::react(&w.handle, &channel.id, &elsewhere.said.id, &w.ayse, "wave")
        .await
        .unwrap_err();
    assert_eq!(wrong.code, "talk.no_such_message");

    let spaces = talk::react(&w.handle, &channel.id, &message, &w.ayse, "no pe")
        .await
        .unwrap_err();
    assert_eq!(spaces.code, "talk.bad_emoji");
    Ok(())
}

#[tokio::test]
async fn a_record_message_keeps_each_emoji_and_its_author_clears_one() -> Result<()> {
    let w = workspace("2026-10-14T05:00:00Z").await?;
    let record = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let written = talk::write(
        &w.handle,
        &w.ayse,
        &talk::About::Record {
            kind: "sample".into(),
            id: record.into(),
            screen: "lab_samples.sample".into(),
            label: None,
        },
        "The truck left.",
        &[],
    )
    .await?;
    let message = written.said.id;

    let hers = talk::react_on(&w.handle, "sample", record, &message, &w.ayse, "wave").await?;
    assert_eq!(hers.mine, vec!["wave".to_string()]);
    assert_eq!(hers.counts[0].count, 1);

    let beside = talk::react_on(&w.handle, "sample", record, &message, &w.ayse, "star").await?;
    assert_eq!(beside.mine, vec!["star".to_string(), "wave".to_string()]);
    assert_eq!(beside.counts.len(), 2);

    let his = talk::react_on(&w.handle, "sample", record, &message, &w.mehmet, "wave").await?;
    let wave = his
        .counts
        .iter()
        .find(|row| row.emoji == "wave")
        .expect("wave");
    assert_eq!(wave.count, 2);
    assert_eq!(his.mine, vec!["wave".to_string()]);

    let cleared = talk::react_on(&w.handle, "sample", record, &message, &w.ayse, "wave").await?;
    assert_eq!(cleared.mine, vec!["star".to_string()]);
    let wave = cleared
        .counts
        .iter()
        .find(|row| row.emoji == "wave")
        .expect("mehmet's wave");
    assert_eq!(wave.count, 1);

    let wrong = talk::react_on(&w.handle, "ticket", record, &message, &w.ayse, "wave")
        .await
        .unwrap_err();
    assert_eq!(wrong.code, "talk.no_such_message");
    Ok(())
}

#[derive(Debug, SurrealValue)]
struct Sent {
    address: String,
}

async fn posted(handle: &Handle) -> Result<Vec<String>> {
    let mut response = handle
        .conn()
        .query("SELECT address FROM mail WHERE kind = 'mail_group'")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let rows: Vec<Sent> = response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(rows.into_iter().map(|row| row.address).collect())
}

#[tokio::test]
async fn a_list_sends_every_post_to_each_member() -> Result<()> {
    let w = workspace("2026-10-14T05:00:00Z").await?;
    let ctx = Ctx::system(&w.db, &Store::in_memory(), "acme").await?;
    let members = vec!["A@Example.com".to_string(), "b@example.com".to_string()];
    let group = mail_group::save(
        ctx.handle(),
        mail_group::Writing {
            id: None,
            name: "Operations",
            members: &members,
            moderated: false,
            accepts_outside: false,
            moderators: &[],
            banned: &[],
        },
    )
    .await?;
    assert_eq!(
        group.members,
        vec!["a@example.com".to_string(), "b@example.com".to_string()]
    );

    assert_eq!(
        mail_group::post(&ctx, &group.id, None, "Hello", "The truck left.")
            .await?
            .queued,
        2
    );
    assert_eq!(
        mail_group::post(&ctx, &group.id, None, "Again", "")
            .await?
            .queued,
        2
    );
    let first = posted(ctx.handle()).await?;
    assert_eq!(first.len(), 4);
    assert_eq!(
        first
            .iter()
            .filter(|address| *address == "a@example.com")
            .count(),
        2
    );
    assert_eq!(
        first
            .iter()
            .filter(|address| *address == "b@example.com")
            .count(),
        2
    );

    let one = vec!["a@example.com".to_string()];
    mail_group::save(
        ctx.handle(),
        mail_group::Writing {
            id: Some(&group.id),
            name: "Operations",
            members: &one,
            moderated: false,
            accepts_outside: false,
            moderators: &[],
            banned: &[],
        },
    )
    .await?;
    assert_eq!(
        mail_group::post(&ctx, &group.id, None, "Only one", "Still here.")
            .await?
            .queued,
        1
    );
    let later = posted(ctx.handle()).await?;
    assert_eq!(later.len(), 5);
    assert_eq!(
        later
            .iter()
            .filter(|address| *address == "b@example.com")
            .count(),
        2
    );

    let broken = vec!["not an email".to_string()];
    let bad = mail_group::save(
        ctx.handle(),
        mail_group::Writing {
            id: None,
            name: "Broken",
            members: &broken,
            moderated: false,
            accepts_outside: false,
            moderators: &[],
            banned: &[],
        },
    )
    .await
    .unwrap_err();
    assert_eq!(bad.code, "mail.group_bad_address");
    let nobody: Vec<String> = Vec::new();
    let empty = mail_group::save(
        ctx.handle(),
        mail_group::Writing {
            id: None,
            name: "Nobody",
            members: &nobody,
            moderated: false,
            accepts_outside: false,
            moderators: &[],
            banned: &[],
        },
    )
    .await?;
    let none = mail_group::post(&ctx, &empty.id, None, "Hello", "")
        .await
        .unwrap_err();
    assert_eq!(none.code, "mail.group_empty");
    let blank = mail_group::post(&ctx, &group.id, None, "  ", "x")
        .await
        .unwrap_err();
    assert_eq!(blank.code, "field.required");
    Ok(())
}

/// A save that cannot finish leaves the list as it was. The deletes and the
/// inserts are one write: a moderator row that refuses to be created rolls
/// the new members, and the new name, back with it.
#[tokio::test]
async fn a_save_that_cannot_finish_leaves_the_list_as_it_was() -> Result<()> {
    let w = workspace("2026-10-14T05:00:00Z").await?;
    let ctx = Ctx::system(&w.db, &Store::in_memory(), "acme").await?;
    let members = vec!["a@example.com".to_string()];
    let moderators = vec!["mod@example.com".to_string()];
    let banned = vec!["spam@example.com".to_string()];
    let group = mail_group::save(
        ctx.handle(),
        writing(
            None,
            "Operations",
            &members,
            true,
            false,
            &moderators,
            &banned,
        ),
    )
    .await?;

    ctx.handle()
        .conn()
        .query(
            "DEFINE EVENT OVERWRITE moderator_refused ON TABLE mail_group_moderator
             WHEN $event = \"CREATE\" THEN { THROW 'refused' };",
        )
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    let next = vec!["b@example.com".to_string()];
    let refused = mail_group::save(
        ctx.handle(),
        writing(
            Some(&group.id),
            "Renamed",
            &next,
            true,
            false,
            &moderators,
            &banned,
        ),
    )
    .await
    .expect_err("the moderator row is refused");
    assert!(!refused.code.is_empty(), "{refused:?}");

    let kept = mail_group::one(ctx.handle(), &group.id).await?;
    assert_eq!(kept.name, "Operations");
    assert_eq!(kept.members, vec!["a@example.com".to_string()]);
    assert_eq!(kept.moderators, vec!["mod@example.com".to_string()]);
    assert_eq!(kept.banned, vec!["spam@example.com".to_string()]);
    Ok(())
}

/// Delivery that fails leaves the post waiting, so a moderator can decide
/// again. Approving first and then failing the queue used to stick the post
/// at `approved`, and the second decision was refused.
#[tokio::test]
async fn a_failed_delivery_leaves_the_post_waiting() -> Result<()> {
    let w = workspace("2026-10-14T07:00:00Z").await?;
    let ctx = Ctx::system(&w.db, &Store::in_memory(), "acme").await?;
    let members = vec!["a@example.com".to_string()];
    let moderators = vec!["mod@example.com".to_string()];
    let group = mail_group::save(
        ctx.handle(),
        writing(None, "Operations", &members, true, false, &moderators, &[]),
    )
    .await?;
    let held = mail_group::post(
        &ctx,
        &group.id,
        Some("a@example.com"),
        "Hello",
        "The truck left.",
    )
    .await?;
    assert!(held.waiting);

    ctx.handle()
        .conn()
        .query(
            "DEFINE EVENT OVERWRITE mail_group_refused ON TABLE mail
             WHEN $event = \"CREATE\" AND $after.kind = 'mail_group'
             THEN { THROW 'refused' };",
        )
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    let refused = mail_group::decide(&ctx, &held.id, "mod@example.com", true, "")
        .await
        .expect_err("the members' mail is refused");
    assert!(!refused.code.is_empty(), "{refused:?}");
    assert_eq!(post_state(ctx.handle(), &held.id).await?, "waiting");

    ctx.handle()
        .conn()
        .query("REMOVE EVENT mail_group_refused ON TABLE mail;")
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    let approved = mail_group::decide(&ctx, &held.id, "mod@example.com", true, "Go").await?;
    assert_eq!(approved.state, "approved");
    let sent = notices(ctx.handle()).await?;
    assert_eq!(
        sent.iter()
            .filter(|mail| mail.kind == "mail_group" && mail.about == held.id)
            .count(),
        1
    );
    Ok(())
}

async fn post_state(handle: &Handle, id: &str) -> Result<String> {
    let found: Option<String> = handle
        .conn()
        .query("SELECT VALUE state FROM ONLY type::record('mail_group_post', $id)")
        .bind(("id", id.to_string()))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    Ok(found.unwrap_or_default())
}

#[derive(Debug, SurrealValue)]
struct Notice {
    kind: String,
    about: String,
    address: String,
    body: String,
}

async fn notices(handle: &Handle) -> Result<Vec<Notice>> {
    let mut response = handle
        .conn()
        .query("SELECT kind, about, address, body FROM mail")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)
}

fn writing<'a>(
    id: Option<&'a str>,
    name: &'a str,
    members: &'a [String],
    moderated: bool,
    accepts_outside: bool,
    moderators: &'a [String],
    banned: &'a [String],
) -> mail_group::Writing<'a> {
    mail_group::Writing {
        id,
        name,
        members,
        moderated,
        accepts_outside,
        moderators,
        banned,
    }
}

#[tokio::test]
async fn a_moderated_post_waits_and_the_sender_is_told() -> Result<()> {
    let w = workspace("2026-10-14T06:00:00Z").await?;
    let ctx = Ctx::system(&w.db, &Store::in_memory(), "acme").await?;
    let members = vec!["a@example.com".to_string(), "b@example.com".to_string()];
    let moderators = vec!["mod@example.com".to_string()];
    let banned = vec!["spam@example.com".to_string()];
    let group = mail_group::save(
        ctx.handle(),
        writing(
            None,
            "Operations",
            &members,
            true,
            true,
            &moderators,
            &banned,
        ),
    )
    .await?;

    let refused = mail_group::post(&ctx, &group.id, Some("spam@example.com"), "Buy this", "")
        .await
        .unwrap_err();
    assert_eq!(refused.code, "mail.group_banned");

    let held = mail_group::post(
        &ctx,
        &group.id,
        Some("A@Example.com"),
        "Hello",
        "The truck left.",
    )
    .await?;
    assert!(held.waiting);
    assert_eq!(held.queued, 0);
    assert!(
        notices(ctx.handle())
            .await?
            .iter()
            .all(|mail| mail.kind != "mail_group")
    );

    let stranger = mail_group::decide(&ctx, &held.id, "a@example.com", true, "")
        .await
        .unwrap_err();
    assert_eq!(stranger.code, "mail.group_not_moderator");

    let approved = mail_group::decide(&ctx, &held.id, "Mod@Example.com", true, "Go ahead").await?;
    assert_eq!(approved.state, "approved");
    let sent = notices(ctx.handle()).await?;
    let mut to_members = sent
        .iter()
        .filter(|mail| mail.kind == "mail_group" && mail.about == held.id)
        .map(|mail| mail.address.as_str())
        .collect::<Vec<_>>();
    to_members.sort_unstable();
    assert_eq!(to_members, vec!["a@example.com", "b@example.com"]);
    let told = sent
        .iter()
        .find(|mail| mail.kind == "mail_group_notice" && mail.about == held.id)
        .expect("the sender is told");
    assert_eq!(told.address, "a@example.com");
    assert!(told.body.contains("Go ahead"));

    let again = mail_group::decide(&ctx, &held.id, "mod@example.com", false, "")
        .await
        .unwrap_err();
    assert_eq!(again.code, "mail.group_not_waiting");

    let outside = mail_group::save(
        ctx.handle(),
        writing(None, "Open", &members, false, true, &moderators, &[]),
    )
    .await?;
    let guest = mail_group::post(
        &ctx,
        &outside.id,
        Some("guest@example.com"),
        "May I",
        "A question.",
    )
    .await?;
    assert!(guest.waiting);
    let rejected = mail_group::decide(&ctx, &guest.id, "mod@example.com", false, "Not now").await?;
    assert_eq!(rejected.state, "rejected");
    let after = notices(ctx.handle()).await?;
    assert!(
        after
            .iter()
            .filter(|mail| mail.about == guest.id && mail.kind == "mail_group")
            .count()
            == 0
    );
    let notice = after
        .iter()
        .find(|mail| mail.about == guest.id && mail.kind == "mail_group_notice")
        .expect("the outsider is told");
    assert_eq!(notice.address, "guest@example.com");
    assert!(notice.body.contains("Not now"));

    let closed = mail_group::save(
        ctx.handle(),
        writing(None, "Closed", &members, false, false, &[], &[]),
    )
    .await?;
    let outsider = mail_group::post(&ctx, &closed.id, Some("guest@example.com"), "Hello", "")
        .await
        .unwrap_err();
    assert_eq!(outsider.code, "mail.group_outsider");

    let no_mod = mail_group::save(
        ctx.handle(),
        writing(None, "Nobody decides", &members, true, false, &[], &[]),
    )
    .await
    .unwrap_err();
    assert_eq!(no_mod.code, "mail.group_no_moderator");
    Ok(())
}

#[derive(Debug, SurrealValue)]
struct Probe {
    id: String,
    label: String,
    archived: bool,
}

fn rule(table: &str, days: i64, value: Option<&str>, mode: &str, enabled: Option<bool>) -> NewRule {
    NewRule {
        id: None,
        table: table.into(),
        time_field: "created_at".into(),
        days,
        filter_field: value.map(|_| "label".into()),
        filter_value: value.map(str::to_string),
        mode: mode.into(),
        enabled,
    }
}

async fn probes(handle: &Handle) -> Result<Vec<Probe>> {
    let mut response = handle
        .conn()
        .query("SELECT record::id(id) AS id, label, archived FROM recycle_probe ORDER BY id")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    response
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)
}

#[tokio::test]
async fn a_rule_archives_or_deletes_only_what_is_older_and_a_preview_writes_nothing() -> Result<()>
{
    let w = workspace("2026-10-14T05:00:00Z").await?;
    let now = DateTime::parse_from_rfc3339("2026-10-14T05:00:00Z")
        .expect("an instant")
        .with_timezone(&Utc);
    let cut = now - Duration::days(30);
    let old = cut - Duration::seconds(1);
    let fresh = cut + Duration::seconds(1);
    w.handle
        .conn()
        .query(
            "DEFINE TABLE recycle_probe SCHEMAFULL PERMISSIONS FOR select FULL;
             DEFINE FIELD created_at ON recycle_probe TYPE datetime;
             DEFINE FIELD label ON recycle_probe TYPE string;
             DEFINE FIELD archived ON recycle_probe TYPE bool DEFAULT false;
             CREATE type::record('recycle_probe', 'old') SET created_at = $old, label = 'old', archived = false;
             CREATE type::record('recycle_probe', 'edge') SET created_at = $cut, label = 'old', archived = false;
             CREATE type::record('recycle_probe', 'fresh') SET created_at = $fresh, label = 'old', archived = false;
             CREATE type::record('recycle_probe', 'other') SET created_at = $old, label = 'other', archived = false;",
        )
        .bind(("old", old))
        .bind(("cut", cut))
        .bind(("fresh", fresh))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    let saved = recycle::save(
        &w.handle,
        &rule("recycle_probe", 30, Some("old"), "archive", Some(true)),
    )
    .await?;
    let mut seen = recycle::preview(&w.handle, &saved.id, now).await?;
    seen.sort();
    assert_eq!(seen, vec!["old".to_string()]);
    assert!(probes(&w.handle).await?.iter().all(|row| !row.archived));

    let first = recycle::apply(&w.handle, now).await?;
    assert_eq!(first.archived, 1);
    assert_eq!(first.deleted, 0);
    let rows = probes(&w.handle).await?;
    assert!(
        rows.iter()
            .find(|row| row.id == "old")
            .is_some_and(|row| row.archived)
    );
    assert!(
        rows.iter()
            .find(|row| row.id == "edge")
            .is_some_and(|row| !row.archived)
    );
    assert!(
        rows.iter()
            .find(|row| row.id == "fresh")
            .is_some_and(|row| !row.archived)
    );
    assert!(
        rows.iter()
            .find(|row| row.id == "other")
            .is_some_and(|row| !row.archived)
    );

    let again = recycle::apply(&w.handle, now).await?;
    assert_eq!(again.archived, 0);

    let mut off = rule("recycle_probe", 30, Some("old"), "archive", Some(false));
    off.id = Some(saved.id.clone());
    recycle::save(&w.handle, &off).await?;
    w.handle
        .conn()
        .query("CREATE type::record('recycle_probe', 'second') SET created_at = $old, label = 'old', archived = false;")
        .bind(("old", old))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    let mut preview = recycle::preview(&w.handle, &saved.id, now).await?;
    preview.sort();
    assert_eq!(preview, vec!["second".to_string()]);
    let skipped = recycle::apply(&w.handle, now).await?;
    assert_eq!(skipped.archived, 0);
    assert!(
        probes(&w.handle)
            .await?
            .iter()
            .find(|row| row.id == "second")
            .is_some_and(|row| !row.archived)
    );

    recycle::save(
        &w.handle,
        &rule("recycle_probe", 30, Some("drop"), "delete", Some(true)),
    )
    .await?;
    w.handle
        .conn()
        .query("CREATE type::record('recycle_probe', 'drop') SET created_at = $old, label = 'drop', archived = false;")
        .bind(("old", old))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    let gone = recycle::apply(&w.handle, now).await?;
    assert_eq!(gone.deleted, 1);
    assert_eq!(gone.archived, 0);
    assert!(probes(&w.handle).await?.iter().all(|row| row.id != "drop"));

    let secret = recycle::save(
        &w.handle,
        &rule("mail_box_secret", 30, None, "delete", Some(true)),
    )
    .await
    .unwrap_err();
    assert_eq!(secret.code, "platform.recycle_private");
    let days = recycle::save(
        &w.handle,
        &rule("recycle_probe", 0, Some("old"), "archive", Some(true)),
    )
    .await
    .unwrap_err();
    assert_eq!(days.code, "platform.recycle_bad_days");
    Ok(())
}

/// Only a datetime column this table really stores may be a rule clock.
/// A text column, an optional one and a name the table does not have are all
/// refused when the rule is saved.
#[tokio::test]
async fn a_recycle_rule_takes_only_a_datetime_field_the_table_stores() -> Result<()> {
    let w = workspace("2026-10-14T05:00:00Z").await?;
    w.handle
        .conn()
        .query(
            "DEFINE TABLE recycle_kind SCHEMAFULL;
             DEFINE FIELD at ON recycle_kind TYPE datetime DEFAULT time::now() READONLY;
             DEFINE FIELD text_at ON recycle_kind TYPE string;
             DEFINE FIELD maybe_at ON recycle_kind TYPE option<datetime>;",
        )
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    for (table, field) in [
        ("recycle_kind", "text_at"),
        ("recycle_kind", "missing_at"),
        ("recycle_kind", "maybe_at"),
        ("no_such_table", "at"),
    ] {
        let mut asked = rule(table, 30, None, "delete", Some(true));
        asked.time_field = field.into();
        let refused = recycle::save(&w.handle, &asked).await.unwrap_err();
        assert_eq!(
            refused.code, "platform.recycle_not_a_datetime",
            "{table}.{field} was taken as a clock"
        );
        assert_eq!(
            refused.field.as_deref(),
            Some("timeField"),
            "{table}.{field}"
        );
    }

    let mut kept = rule("recycle_kind", 30, None, "delete", Some(true));
    kept.time_field = "at".into();
    let saved = recycle::save(&w.handle, &kept).await?;
    assert_eq!(saved.time_field, "at");
    Ok(())
}

/// A row whose clock is NONE is open, not old. SurrealDB orders NONE before a
/// datetime, so the clause must ask for a datetime value before it compares.
#[tokio::test]
async fn a_recycle_rule_keeps_a_row_whose_date_is_missing() -> Result<()> {
    let w = workspace("2026-10-14T05:00:00Z").await?;
    let now = DateTime::parse_from_rfc3339("2026-10-14T05:00:00Z")
        .expect("an instant")
        .with_timezone(&Utc);
    let cut = now - Duration::days(30);
    let old = cut - Duration::seconds(1);
    let fresh = cut + Duration::seconds(1);
    w.handle
        .conn()
        .query(
            "DEFINE TABLE recycle_open SCHEMALESS;
             CREATE recycle_open:open SET label = 1;
             DEFINE FIELD at ON recycle_open TYPE datetime;
             CREATE recycle_open:old SET at = $old;
             CREATE recycle_open:fresh SET at = $fresh;",
        )
        .bind(("old", old))
        .bind(("fresh", fresh))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    let mut asked = rule("recycle_open", 30, None, "delete", Some(true));
    asked.time_field = "at".into();
    let saved = recycle::save(&w.handle, &asked).await?;
    let mut seen = recycle::preview(&w.handle, &saved.id, now).await?;
    seen.sort();
    assert_eq!(seen, vec!["old".to_string()]);

    let gone = recycle::apply(&w.handle, now).await?;
    assert_eq!(gone.deleted, 1);
    let mut left = w
        .handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM recycle_open ORDER BY id")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let ids: Vec<String> = left
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    assert_eq!(ids, vec!["fresh".to_string(), "open".to_string()]);
    Ok(())
}

/// A rule saved before this change may name a text column or a field the
/// table does not have. The night switches it off, says why, and leaves every
/// row alone; the good rule beside it still runs.
#[tokio::test]
async fn a_saved_rule_with_a_bad_field_is_switched_off_and_run_by_nobody() -> Result<()> {
    let w = workspace("2026-10-14T05:00:00Z").await?;
    let now = DateTime::parse_from_rfc3339("2026-10-14T05:00:00Z")
        .expect("an instant")
        .with_timezone(&Utc);
    let old = now - Duration::days(31);
    w.handle
        .conn()
        .query(
            "DEFINE TABLE recycle_junk SCHEMALESS;
             CREATE recycle_junk:old SET at = $old;
             CREATE recycle_junk:open SET label = 1;
             CREATE recycle_junk:text SET text_at = $text;
             CREATE recycle_junk:misspelled SET created_at = $text;
             DEFINE FIELD at ON recycle_junk TYPE datetime;
             DEFINE FIELD text_at ON recycle_junk TYPE string;
             CREATE recycle_rule:bad_field SET
                 table = 'recycle_junk', time_field = 'created_at', days = 1,
                 mode = 'delete', enabled = true;
             CREATE recycle_rule:bad_type SET
                 table = 'recycle_junk', time_field = 'text_at', days = 1,
                 mode = 'delete', enabled = true;",
        )
        .bind(("old", old))
        .bind(("text", "2020-01-01T00:00:00Z"))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;

    let mut good = rule("recycle_junk", 30, None, "delete", Some(true));
    good.time_field = "at".into();
    let saved = recycle::save(&w.handle, &good).await?;
    let gone = recycle::apply(&w.handle, now).await?;
    assert_eq!(gone.deleted, 1, "a bad rule ran");
    assert_eq!(
        gone.switched_off,
        vec!["bad_field".to_string(), "bad_type".to_string()],
        "the night did not say which rules it switched off"
    );

    let rules = recycle::list(&w.handle).await?;
    assert!(
        rules
            .iter()
            .find(|rule| rule.id == "bad_field")
            .is_some_and(|rule| !rule.enabled),
        "the rule on a missing field is still on"
    );
    assert!(
        rules
            .iter()
            .find(|rule| rule.id == "bad_type")
            .is_some_and(|rule| !rule.enabled),
        "the rule on a text field is still on"
    );
    assert!(
        rules
            .iter()
            .find(|rule| rule.id == saved.id)
            .is_some_and(|rule| rule.enabled),
        "the good rule was switched off"
    );

    let mut left = w
        .handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM recycle_junk ORDER BY id")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let ids: Vec<String> = left
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    assert_eq!(
        ids,
        vec![
            "misspelled".to_string(),
            "open".to_string(),
            "text".to_string()
        ]
    );
    Ok(())
}

/// A person in one company previews and deletes that company's old rows.
/// The other company's old invoice stays (spec 189).
#[tokio::test]
async fn recycle_keeps_to_the_companies_the_person_is_in() -> Result<()> {
    let w = workspace("2026-10-14T05:00:00Z").await?;
    let now = DateTime::parse_from_rfc3339("2026-10-14T05:00:00Z")
        .expect("an instant")
        .with_timezone(&Utc);
    let old = now - Duration::days(31);
    w.handle
        .conn()
        .query(format!(
            "DEFINE TABLE invoice SCHEMALESS {rule};
             DEFINE FIELD created_at ON invoice TYPE datetime;
             CREATE company:subsidiary SET name = 'Subsidiary';
             CREATE invoice:home SET company = company:the, created_at = $old;
             CREATE invoice:side SET company = company:subsidiary, created_at = $old;",
            rule = company::RULE
        ))
        .bind(("old", old))
        .await
        .map_err(xlarge_platform::error::AppError::from)?
        .check()
        .map_err(xlarge_platform::error::AppError::from)?;
    identity::add_company_member(&w.handle, "subsidiary", &w.ayse).await?;
    let grant = identity::sign_in(&w.handle, "ayse@example.com", "a long enough password").await?;
    let ayse = Ctx::open(&w.db, &Store::in_memory(), "acme", &grant.token).await?;
    let saved = recycle::save(&w.handle, &rule("invoice", 30, None, "delete", Some(true))).await?;
    let mut seen = recycle::preview(ayse.handle(), &saved.id, now).await?;
    seen.sort();
    assert_eq!(seen, vec!["side".to_string()]);
    let gone = recycle::apply(ayse.handle(), now).await?;
    assert_eq!(gone.deleted, 1);
    let mut left = w
        .handle
        .conn()
        .query("SELECT VALUE record::id(id) FROM invoice ORDER BY id")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let ids: Vec<String> = left
        .take(0)
        .map_err(xlarge_platform::error::AppError::from)?;
    assert_eq!(ids, vec!["home".to_string()]);
    Ok(())
}
