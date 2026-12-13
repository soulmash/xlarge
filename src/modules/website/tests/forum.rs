//! A forum (spec 179, gap B25). A portal customer asks, answers, votes once
//! and accepts. A moderator hides. A draft forum is not on the page. A
//! question carries tags and the board filters by one; accepted answers and
//! votes make karma. The author is not drawn.

use xlarge_module_website::draw;
use xlarge_module_website::forum;
use xlarge_module_website::model::{ForumChange, NewForum};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;

async fn ready() -> Result<Handle> {
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::migrate(&db).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    xlarge_platform::identity::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;
    Ok(handle)
}

#[tokio::test]
async fn a_question_is_answered_voted_accepted_and_then_hidden() -> Result<()> {
    let handle = ready().await?;
    let kiln = forum::create_forum(
        &handle,
        NewForum {
            name: "Kiln".into(),
            slug: "kiln".into(),
            description: None,
        },
    )
    .await?;
    let refused = forum::ask(
        &handle,
        "partner:ada",
        &kiln.id,
        "Heat",
        "How hot",
        Some("heat"),
        &[],
    )
    .await
    .expect_err("a draft forum");
    assert_eq!(refused.code, "website.not_found");
    assert!(forum::boards(&handle).await?.is_empty());

    let glass = forum::create_forum(
        &handle,
        NewForum {
            name: "Glass".into(),
            slug: "glass".into(),
            description: Some("How to hold it".into()),
        },
    )
    .await?;
    let glass = forum::update_forum(
        &handle,
        &glass.id,
        ForumChange {
            version: glass.version,
            published: Some(true),
            ..ForumChange::default()
        },
    )
    .await?;
    assert!(glass.published);
    let names: Vec<String> = forum::boards(&handle)
        .await?
        .into_iter()
        .map(|row| row.slug)
        .collect();
    assert_eq!(names, vec!["glass".to_string()]);

    let asked = forum::ask(
        &handle,
        " partner:ada ",
        &glass.id,
        "How to hold it",
        "Carefully <script>alert(1)</script>",
        Some("hold"),
        &["Glass".into(), "careful-handling".into(), " glass ".into()],
    )
    .await?;
    assert_eq!(asked.author, "partner:ada");
    assert_eq!(asked.slug, "hold");
    assert_eq!(asked.tags, vec!["glass", "careful-handling"]);
    assert!(asked.accepted.is_none());
    let too_many = forum::ask(
        &handle,
        "partner:ada",
        &glass.id,
        "Six tags",
        "One too many",
        Some("six-tags"),
        &[
            "a".into(),
            "b".into(),
            "c".into(),
            "d".into(),
            "e".into(),
            "f".into(),
        ],
    )
    .await
    .expect_err("at most five tags");
    assert_eq!(too_many.code, "website.forum.too_many_tags");
    let bad_tag = forum::ask(
        &handle,
        "partner:ada",
        &glass.id,
        "A bad tag",
        "Two words",
        Some("bad-tag"),
        &["two words".into()],
    )
    .await
    .expect_err("a tag is one word");
    assert_eq!(bad_tag.code, "website.forum.bad_tag");
    let narrowed = forum::board_with_tag(&handle, "glass", Some("careful-handling"))
        .await?
        .expect("the board");
    assert_eq!(narrowed.questions.len(), 1);
    assert_eq!(
        narrowed.questions[0].tags,
        vec!["glass", "careful-handling"]
    );
    let elsewhere = forum::board_with_tag(&handle, "glass", Some("kiln"))
        .await?
        .expect("the board");
    assert!(elsewhere.questions.is_empty());

    let not_yours = forum::accept(&handle, "partner:bert", &asked.id, "missing", asked.version)
        .await
        .expect_err("not the asker");
    assert_eq!(not_yours.code, "website.forum.not_yours");

    let reply = forum::reply(&handle, "partner:bert", &asked.id, "With two hands").await?;
    assert_eq!(reply.author, "partner:bert");

    let up = forum::vote(&handle, "partner:ada", "answer", &reply.id, 1).await?;
    assert_eq!(up.score, 1);
    let both = forum::vote(&handle, "partner:bert", "answer", &reply.id, 1).await?;
    assert_eq!(both.score, 2);
    let replaced = forum::vote(&handle, "partner:ada", "answer", &reply.id, -1).await?;
    assert_eq!(replaced.direction, -1);
    assert_eq!(replaced.score, 0, "a second vote replaces the first");
    let question_vote = forum::vote(&handle, "partner:ada", "question", &asked.id, 1).await?;
    assert_eq!(question_vote.score, 1);
    let again = forum::vote(&handle, "partner:ada", "question", &asked.id, 1).await?;
    assert_eq!(again.id, question_vote.id);
    assert_eq!(again.score, 1);
    let bad = forum::vote(&handle, "partner:ada", "answer", &reply.id, 0)
        .await
        .expect_err("not a direction");
    assert_eq!(bad.code, "website.forum.bad_vote");
    let bad_kind = forum::vote(&handle, "partner:ada", "note", &reply.id, 1)
        .await
        .expect_err("not a target");
    assert_eq!(bad_kind.code, "website.forum.bad_kind");

    let accepted =
        forum::accept(&handle, "partner:ada", &asked.id, &reply.id, asked.version).await?;
    assert_eq!(accepted.accepted.as_deref(), Some(reply.id.as_str()));

    // Bert: five for the accepted answer. The two votes on that answer cancel
    // (his upvote and Ada's downvote). Ada: one from her upvote on the
    // question she asked.
    assert_eq!(forum::karma_of(&handle, "partner:bert").await?, 5);
    assert_eq!(forum::karma_of(&handle, "partner:ada").await?, 1);
    assert_eq!(forum::karma_of(&handle, "partner:cleo").await?, 0);

    let open = forum::thread(&handle, "glass", "hold", Some("partner:ada"))
        .await?
        .expect("the question");
    assert!(open.mine);
    assert_eq!(open.tags, vec!["glass", "careful-handling"]);
    assert_eq!(open.score, 1);
    assert_eq!(open.answers.len(), 1);
    assert!(open.answers[0].accepted);
    assert_eq!(open.answers[0].score, 0);
    let page = draw::forum_thread("default", "en", &open, Some("token"));
    assert!(page.contains("Accepted answer"), "{page}");
    assert!(page.contains("With two hands"), "{page}");
    assert!(page.contains("#glass"), "{page}");
    assert!(page.contains("&lt;script&gt;"), "{page}");
    assert!(!page.contains("<script"), "{page}");
    assert!(!page.contains("partner:ada"), "{page}");
    assert!(!page.contains("partner:bert"), "{page}");
    let paths = forum::public_paths(&handle).await?;
    assert!(paths.contains(&"/forum".to_string()));
    assert!(paths.contains(&"/forum/glass".to_string()));
    assert!(paths.contains(&"/forum/glass/hold".to_string()));
    assert!(!paths.iter().any(|path| path.contains("kiln")));

    let hidden_answer = forum::hide_answer(&handle, &reply.id, reply.version, true).await?;
    assert!(hidden_answer.hidden);
    let after = forum::thread(&handle, "glass", "hold", Some("partner:ada"))
        .await?
        .expect("still open");
    assert!(after.answers.is_empty());
    let voted = forum::vote(&handle, "partner:ada", "answer", &reply.id, 1)
        .await
        .expect_err("a hidden answer");
    assert_eq!(voted.code, "website.not_found");

    let stale = forum::hide_question(&handle, &asked.id, 99, true)
        .await
        .expect_err("the version moved");
    assert_eq!(stale.code, "website.stale");
    forum::hide_question(&handle, &asked.id, after.version, true).await?;
    assert!(
        forum::thread(&handle, "glass", "hold", None)
            .await?
            .is_none()
    );
    let paths = forum::public_paths(&handle).await?;
    assert!(!paths.contains(&"/forum/glass/hold".to_string()));
    assert!(forum::board(&handle, "kiln").await?.is_none());
    Ok(())
}
