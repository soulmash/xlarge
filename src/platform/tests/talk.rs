//! People talking (spec 077), as the platform keeps it: one conversation per
//! record and per pair whoever writes first, the people taking part told once
//! while unread, a message taken back by its writer alone, the rule accepted
//! before writing to another, the night's sweep by each kind's years, and a
//! deleted account's messages on a record said by nobody while their
//! conversations with others go (A33).

use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::notify;
use xlarge_platform::page::Page;
use xlarge_platform::talk::{self, About};
use xlarge_platform::tenant::{self, NewTenant};

struct Workspace {
    handle: Handle,
    ayse: String,
    mehmet: String,
    zeynep: String,
}

async fn workspace() -> Result<Workspace> {
    workspace_on(Db::in_memory().await?).await
}

async fn workspace_on(db: Db) -> Result<Workspace> {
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
        handle,
        ayse,
        mehmet,
        zeynep,
    })
}

fn sample(id: &str) -> About {
    About::Record {
        kind: "sample".into(),
        id: id.into(),
        screen: "lab_samples.sample".into(),
        label: Some("S-0012".into()),
    }
}

/// The notices about conversations one person has not read.
async fn unread_talk(handle: &Handle, person: &str) -> Result<Vec<notify::Notification>> {
    Ok(notify::unread(handle, person, Role::Staff)
        .await?
        .into_iter()
        .filter(|n| n.code.starts_with("talk."))
        .collect())
}

#[tokio::test]
async fn a_record_has_one_conversation_and_its_messages_newest_first() -> Result<()> {
    let w = workspace().await?;
    let about = sample("01SAMPLE");
    assert_eq!(about.talk(), talk::on_record("sample", "01SAMPLE"));
    assert_ne!(about.talk(), talk::on_record("sample", "01OTHER"));
    assert_ne!(about.talk(), talk::on_record("partner", "01SAMPLE"));
    // Nothing before its first message.
    assert!(talk::find(&w.handle, &about.talk()).await?.is_none());

    talk::write(&w.handle, &w.ayse, &about, "  Is the pH redone?  ", &[]).await?;
    talk::write(&w.handle, &w.mehmet, &about, "Yes, this morning.", &[]).await?;
    let found = talk::find(&w.handle, &about.talk())
        .await?
        .expect("the conversation");
    assert_eq!(found.record(), Some(("sample", "01SAMPLE")));
    assert_eq!(found.notice_about(), "01SAMPLE");

    let page = talk::page(&w.handle, &about.talk(), &Page::default()).await?;
    let texts: Vec<_> = page
        .rows
        .iter()
        .map(|s| s.text.clone().unwrap_or_default())
        .collect();
    assert_eq!(texts, ["Yes, this morning.", "Is the pH redone?"]);
    assert_eq!(
        page.rows[1].by.as_ref().and_then(|by| by.name.as_deref()),
        Some("Ayse Kaya")
    );

    // Empty and too long are refused, on the box.
    let empty = talk::write(&w.handle, &w.ayse, &about, "   ", &[])
        .await
        .unwrap_err();
    assert_eq!(empty.code, "talk.empty");
    let long = "a".repeat(talk::LONGEST + 1);
    let refused = talk::write(&w.handle, &w.ayse, &about, &long, &[])
        .await
        .unwrap_err();
    assert_eq!(refused.code, "talk.too_long");
    Ok(())
}

#[tokio::test]
async fn the_people_taking_part_are_told_once_while_unread() -> Result<()> {
    let w = workspace().await?;
    let about = sample("01SAMPLE");
    // Ayse names Mehmet: he is told, she is not.
    let written = talk::write(
        &w.handle,
        &w.ayse,
        &about,
        "Mehmet, look?",
        std::slice::from_ref(&w.mehmet),
    )
    .await?;
    assert_eq!(written.told, std::slice::from_ref(&w.mehmet));
    talk::tell_of(&w.handle, &w.ayse, "Ayse Kaya", &about, &written.told).await;
    let told = unread_talk(&w.handle, &w.mehmet).await?;
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].code, "talk.wrote_on");
    assert_eq!(told[0].link.as_deref(), Some("screen:lab_samples.sample"));
    assert!(unread_talk(&w.handle, &w.ayse).await?.is_empty());

    // A second message before he reads tells him nothing more.
    let again = talk::write(&w.handle, &w.ayse, &about, "And the conductivity?", &[]).await?;
    talk::tell_of(&w.handle, &w.ayse, "Ayse Kaya", &about, &again.told).await;
    assert_eq!(unread_talk(&w.handle, &w.mehmet).await?.len(), 1);
    let conversation = talk::find(&w.handle, &about.talk())
        .await?
        .expect("the conversation");
    assert!(talk::unread(&w.handle, &about.talk(), &w.mehmet).await?);

    // He reads it: the notice is read, and the next message tells him again.
    talk::seen(&w.handle, &conversation, &w.mehmet).await?;
    assert!(!talk::unread(&w.handle, &about.talk(), &w.mehmet).await?);
    assert!(unread_talk(&w.handle, &w.mehmet).await?.is_empty());
    let third = talk::write(&w.handle, &w.ayse, &about, "Thanks.", &[]).await?;
    talk::tell_of(&w.handle, &w.ayse, "Ayse Kaya", &about, &third.told).await;
    assert_eq!(unread_talk(&w.handle, &w.mehmet).await?.len(), 1);

    // Mehmet answers: Ayse, who wrote before, is told; Zeynep, who never took
    // part, is not.
    let answer = talk::write(&w.handle, &w.mehmet, &about, "Both redone.", &[]).await?;
    assert_eq!(answer.told, std::slice::from_ref(&w.ayse));
    assert!(unread_talk(&w.handle, &w.zeynep).await?.is_empty());
    assert!(!talk::unread(&w.handle, &about.talk(), &w.zeynep).await?);
    Ok(())
}

#[test]
fn a_conversation_s_id_says_what_it_is_about() {
    use talk::Id;
    assert_eq!(talk::on_record("lab_sample", "01ABC"), "r_lab_sample_01ABC");
    assert_eq!(
        Id::parse("talk:r_lab_sample_01ABC"),
        Some(Id::Record {
            kind: "lab_sample".into(),
            id: "01ABC".into()
        })
    );
    assert_eq!(talk::between("01B", "01A"), "p_01A_01B");
    assert_eq!(
        Id::parse("p_01A_01B"),
        Some(Id::Pair {
            one: "01A".into(),
            other: "01B".into()
        })
    );
    for odd in [
        "r_sample_",
        "r__01A",
        "r_Sample_01A",
        "r_sample_01-A",
        "p_01B_01A",
        "p_01A_01A",
        "x_01A",
        "",
    ] {
        assert_eq!(Id::parse(odd), None, "{odd}");
    }
}

#[tokio::test]
async fn a_writer_takes_back_their_own_message_alone() -> Result<()> {
    let w = workspace().await?;
    let about = sample("01SAMPLE");
    let written = talk::write(&w.handle, &w.ayse, &about, "Wrong sample.", &[]).await?;
    let refused = talk::take_back(&w.handle, &w.mehmet, &written.said.id)
        .await
        .unwrap_err();
    assert_eq!(refused.code, "talk.not_yours", "{refused:?}");
    talk::take_back(&w.handle, &w.ayse, &written.said.id).await?;
    let page = talk::page(&w.handle, &about.talk(), &Page::default()).await?;
    assert!(page.rows[0].taken_back);
    assert_eq!(page.rows[0].text, None);
    // Once.
    let twice = talk::take_back(&w.handle, &w.ayse, &written.said.id)
        .await
        .unwrap_err();
    assert_eq!(twice.code, "talk.not_yours");
    let nothing = talk::take_back(&w.handle, &w.ayse, "01NOTHING")
        .await
        .unwrap_err();
    assert_eq!(nothing.code, "talk.not_yours");
    Ok(())
}

#[tokio::test]
async fn two_people_have_one_conversation_listed_for_both() -> Result<()> {
    let w = workspace().await?;
    assert_eq!(
        talk::between(&w.ayse, &w.mehmet),
        talk::between(&w.mehmet, &w.ayse)
    );
    let ayse_first = About::Pair {
        one: w.ayse.clone(),
        other: w.mehmet.clone(),
    };
    let mehmet_back = About::Pair {
        one: w.mehmet.clone(),
        other: w.ayse.clone(),
    };
    let first = talk::write(
        &w.handle,
        &w.ayse,
        &ayse_first,
        "Lunch?",
        std::slice::from_ref(&w.mehmet),
    )
    .await?;
    talk::tell_of(&w.handle, &w.ayse, "Ayse Kaya", &ayse_first, &first.told).await;
    let told = unread_talk(&w.handle, &w.mehmet).await?;
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].code, "talk.wrote_to_you");
    assert_eq!(
        told[0].link.as_deref(),
        Some(format!("chat:{}", ayse_first.talk()).as_str())
    );
    // Not a second line in the Messages tab: the conversation is the line.
    let messages = notify::messages_page(&w.handle, &w.mehmet, &Page::default()).await?;
    assert!(messages.rows.is_empty());

    talk::write(
        &w.handle,
        &w.mehmet,
        &mehmet_back,
        "Yes.",
        std::slice::from_ref(&w.ayse),
    )
    .await?;
    for (person, other) in [(&w.ayse, &w.mehmet), (&w.mehmet, &w.ayse)] {
        let mine = talk::mine(&w.handle, person).await?;
        assert_eq!(mine.len(), 1, "one conversation for {person}");
        assert_eq!(&mine[0].other.id, other);
        assert_eq!(mine[0].last.as_deref(), Some("Yes."));
        assert!(mine[0].open);
    }
    assert!(talk::mine(&w.handle, &w.zeynep).await?.is_empty());
    let found = talk::find(&w.handle, &ayse_first.talk())
        .await?
        .expect("the conversation");
    assert!(found.is_between(&w.ayse) && found.is_between(&w.mehmet));
    assert!(!found.is_between(&w.zeynep));
    Ok(())
}

/// Eight people writing at once, half of them Ayse and half Mehmet: the
/// first message on a new record and in their conversation, every one kept,
/// in one conversation each (the guard: the conversation's id is the record
/// itself).
async fn eight_at_once(w: &Workspace, record: &str) -> Result<()> {
    let about = sample(record);
    let pair = |i: usize| {
        let (one, other) = if i.is_multiple_of(2) {
            (w.ayse.clone(), w.mehmet.clone())
        } else {
            (w.mehmet.clone(), w.ayse.clone())
        };
        About::Pair { one, other }
    };
    let before = talk::page(
        &w.handle,
        &pair(0).talk(),
        &Page {
            limit: Some(200),
            ..Page::default()
        },
    )
    .await?
    .rows
    .len();
    let writers = (0..8usize).map(|i| {
        let handle = w.handle.clone();
        let (who, record, two) = (
            if i.is_multiple_of(2) {
                w.ayse.clone()
            } else {
                w.mehmet.clone()
            },
            about.clone(),
            pair(i),
        );
        async move {
            talk::write(&handle, &who, &record, &format!("on the record {i}"), &[]).await?;
            talk::write(&handle, &who, &two, &format!("between us {i}"), &[]).await
        }
    });
    for written in futures::future::join_all(writers).await {
        written?;
    }
    let on_record = talk::page(&w.handle, &about.talk(), &Page::default()).await?;
    assert_eq!(on_record.rows.len(), 8, "eight on {record}");
    assert_eq!(
        talk::mine(&w.handle, &w.ayse).await?.len(),
        1,
        "one conversation between the two"
    );
    let between = talk::page(
        &w.handle,
        &pair(0).talk(),
        &Page {
            limit: Some(200),
            ..Page::default()
        },
    )
    .await?;
    assert_eq!(between.rows.len(), before + 8, "eight more between the two");
    Ok(())
}

#[tokio::test]
async fn eight_first_messages_at_once_make_one_conversation() -> Result<()> {
    let w = workspace().await?;
    eight_at_once(&w, "01SAMPLE").await
}

/// The same on a real SurrealDB, five rounds (spec 077, the write-skew rule).
/// A rehearsal, not a test: `just rehearse talk`.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "a rehearsal: just rehearse talk"]
async fn eight_first_messages_at_once_on_a_real_database() -> Result<()> {
    let endpoint = std::env::var("XLARGE_REHEARSAL_DB").expect("XLARGE_REHEARSAL_DB");
    let db = Db::connect_as(
        &endpoint,
        "rehearsal",
        Some(xlarge_platform::db::Credentials {
            username: std::env::var("XLARGE_DB_USER").expect("XLARGE_DB_USER"),
            password: std::env::var("XLARGE_DB_PASS").expect("XLARGE_DB_PASS"),
            level: xlarge_platform::db::Level::Root,
        }),
    )
    .await?;
    let w = workspace_on(db).await?;
    for round in 0..5 {
        eight_at_once(&w, &format!("01ROUND{round}")).await?;
    }
    println!(
        "five rounds of eight people writing first messages at once: one conversation each, every message kept"
    );
    Ok(())
}

#[tokio::test]
async fn the_night_forgets_each_kind_past_its_years() -> Result<()> {
    let w = workspace().await?;
    let floor = 10;
    assert_eq!(talk::pair_years(&w.handle).await?, talk::PAIR_YEARS);
    assert_eq!(
        talk::record_years(&w.handle, floor).await?,
        talk::RECORD_YEARS
    );
    let on_record = sample("01SAMPLE");
    let two = About::Pair {
        one: w.ayse.clone(),
        other: w.mehmet.clone(),
    };
    talk::write(&w.handle, &w.ayse, &on_record, "On the sample.", &[]).await?;
    talk::write(&w.handle, &w.ayse, &two, "Between us.", &[]).await?;
    let now = chrono::Utc::now();
    assert_eq!(
        talk::forget(&w.handle, now, floor).await?,
        talk::Forgotten::default()
    );
    // Three years on, two people's message is past its two years; the
    // record's is kept as long as the record must be.
    let later = now + chrono::Months::new(36);
    let forgotten = talk::forget(&w.handle, later, floor).await?;
    assert_eq!(
        forgotten,
        talk::Forgotten {
            messages: 1,
            conversations: 1
        }
    );
    assert!(talk::find(&w.handle, &two.talk()).await?.is_none());
    assert!(talk::find(&w.handle, &on_record.talk()).await?.is_some());
    // Eleven years on, the record's goes too.
    let much_later = now + chrono::Months::new(132);
    assert_eq!(
        talk::forget(&w.handle, much_later, floor).await?.messages,
        1
    );

    // The owner may shorten two people's to one year and never lengthen it;
    // a record's never below the records' own years.
    assert_eq!(talk::set_years(&w.handle, 1, 10, floor).await?, (1, 10));
    assert_eq!(talk::pair_years(&w.handle).await?, 1);
    for (pairs, records, field) in [
        (3, 10, "pairs"),
        (0, 10, "pairs"),
        (2, 9, "records"),
        (2, 11, "records"),
    ] {
        let refused = talk::set_years(&w.handle, pairs, records, floor)
            .await
            .unwrap_err();
        assert_eq!(refused.code, "talk.years_out_of_range");
        assert_eq!(refused.field.as_deref(), Some(field));
    }
    // A workspace keeping a record longer raises the floor with it.
    assert_eq!(talk::record_years(&w.handle, 15).await?, 15);
    assert_eq!(talk::set_years(&w.handle, 2, 15, 15).await?, (2, 15));
    Ok(())
}

#[tokio::test]
async fn writing_to_a_person_waits_for_the_rule_accepted() -> Result<()> {
    let w = workspace().await?;
    assert!(talk::rule_accepted(&w.handle, &w.ayse).await?.is_none());
    assert!(!talk::may_write_to_people(&w.handle, &w.ayse).await?);
    let stale = talk::accept_rule(&w.handle, &w.ayse, talk::RULE_VERSION + 1)
        .await
        .unwrap_err();
    assert_eq!(stale.code, "talk.rule_changed");
    let accepted = talk::accept_rule(&w.handle, &w.ayse, talk::RULE_VERSION).await?;
    assert_eq!(accepted.version, talk::RULE_VERSION);
    assert!(talk::may_write_to_people(&w.handle, &w.ayse).await?);
    assert!(!talk::may_write_to_people(&w.handle, &w.mehmet).await?);
    Ok(())
}

#[tokio::test]
async fn a_deleted_account_s_record_messages_stay_and_its_chats_go() -> Result<()> {
    let w = workspace().await?;
    let about = sample("01SAMPLE");
    let two = About::Pair {
        one: w.ayse.clone(),
        other: w.mehmet.clone(),
    };
    talk::write(
        &w.handle,
        &w.ayse,
        &about,
        "Mine.",
        std::slice::from_ref(&w.mehmet),
    )
    .await?;
    talk::accept_rule(&w.handle, &w.ayse, talk::RULE_VERSION).await?;
    let written = talk::write(
        &w.handle,
        &w.ayse,
        &two,
        "Between us.",
        std::slice::from_ref(&w.mehmet),
    )
    .await?;
    talk::tell_of(&w.handle, &w.ayse, "Ayse Kaya", &two, &written.told).await;
    talk::write(&w.handle, &w.mehmet, &two, "Yes.", &[]).await?;
    assert_eq!(unread_talk(&w.handle, &w.mehmet).await?.len(), 1);
    identity::delete_account(&w.handle, &w.ayse).await?;

    // On the record: kept, said by nobody, and she is told of nothing more.
    let page = talk::page(&w.handle, &about.talk(), &Page::default()).await?;
    assert_eq!(page.rows[0].text.as_deref(), Some("Mine."));
    assert_eq!(page.rows[0].by, None);
    let answer = talk::write(&w.handle, &w.mehmet, &about, "Noted.", &[]).await?;
    assert!(answer.told.is_empty());
    // Between the two: gone from Mehmet's side too, with its notice, and her
    // accepting the rule with her.
    assert!(talk::mine(&w.handle, &w.mehmet).await?.is_empty());
    assert!(talk::find(&w.handle, &two.talk()).await?.is_none());
    assert!(
        talk::page(&w.handle, &two.talk(), &Page::default())
            .await?
            .rows
            .is_empty()
    );
    assert!(unread_talk(&w.handle, &w.mehmet).await?.is_empty());
    assert!(talk::rule_accepted(&w.handle, &w.ayse).await?.is_none());
    Ok(())
}

#[tokio::test]
async fn no_takeout_carries_two_people_s_conversations() {
    for table in ["chat", "chat_message", "chat_reader"] {
        assert!(xlarge_platform::door::KEPT_OUT.contains(&table), "{table}");
    }
    for table in ["talk", "talk_message", "talk_reader"] {
        assert!(!xlarge_platform::door::KEPT_OUT.contains(&table), "{table}");
    }
}
