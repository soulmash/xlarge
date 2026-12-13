//! The menu a person sees first (spec 153): a workspace being born starts on
//! simple, one that already existed stays on advanced, and a person's tap is
//! not overwritten when the default changes.

use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity;
use xlarge_platform::simple::{self, Mode};
use xlarge_platform::tenant::{self, NewTenant};

async fn workspace() -> Result<(Db, xlarge_platform::db::Handle)> {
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
    Ok((db, handle))
}

#[tokio::test]
async fn a_workspace_being_born_starts_on_simple() -> Result<()> {
    let (_db, handle) = workspace().await?;
    identity::migrate(&handle).await?;
    assert_eq!(simple::default_of(&handle).await?, Mode::Simple);
    Ok(())
}

#[tokio::test]
async fn a_workspace_that_already_existed_stays_on_advanced() -> Result<()> {
    let (_db, handle) = workspace().await?;
    // A restore, and an upgrade, carry the module before this binary's file
    // is applied. No default row is written, and no row is advanced.
    xlarge_platform::schema::carried_before(&handle, &["identity".into()]).await?;
    identity::migrate(&handle).await?;
    assert_eq!(simple::default_of(&handle).await?, Mode::Advanced);
    Ok(())
}

#[tokio::test]
async fn a_persons_tap_stays_when_the_default_changes() -> Result<()> {
    let (_db, handle) = workspace().await?;
    identity::migrate(&handle).await?;
    let person = xlarge_platform::ids::new_id();
    let other = xlarge_platform::ids::new_id();
    simple::choose(&handle, &person, Mode::Advanced).await?;
    simple::set_default(&handle, Mode::Simple).await?;
    assert_eq!(simple::effective(&handle, &person).await?, Mode::Advanced);
    assert_eq!(
        simple::effective(&handle, &other).await?,
        Mode::Simple,
        "someone who never tapped follows the default"
    );
    simple::set_default(&handle, Mode::Advanced).await?;
    assert_eq!(
        simple::choice_of(&handle, &person).await?,
        Some(Mode::Advanced)
    );
    assert_eq!(simple::effective(&handle, &other).await?, Mode::Advanced);

    // A portal, a guest and a script are not accounts. Nothing is written.
    simple::choose(&handle, "portal:subject", Mode::Simple).await?;
    assert_eq!(simple::choice_of(&handle, "portal:subject").await?, None);
    assert_eq!(
        simple::effective(&handle, "portal:subject").await?,
        Mode::Advanced
    );
    Ok(())
}

#[tokio::test]
async fn a_persons_screen_count_goes_up_and_stays_theirs() -> Result<()> {
    let (_db, handle) = workspace().await?;
    identity::migrate(&handle).await?;
    let person = xlarge_platform::ids::new_id();
    let other = xlarge_platform::ids::new_id();

    assert_eq!(simple::opened_by(&handle, &person).await?, Vec::new());
    assert_eq!(simple::note(&handle, &person, "not a screen").await?, None);
    assert_eq!(
        simple::note(&handle, "portal:subject", "partners.list").await?,
        None
    );
    assert_eq!(
        simple::opened_by(&handle, "portal:subject").await?,
        Vec::new()
    );

    assert_eq!(
        simple::note(&handle, &person, "partners.list").await?,
        Some(1)
    );
    assert_eq!(
        simple::note(&handle, &person, "screen:partners.list").await?,
        Some(2)
    );
    assert_eq!(
        simple::note(&handle, &person, "workspace.modules").await?,
        Some(1)
    );
    assert_eq!(
        simple::opened_by(&handle, &person).await?,
        vec![
            simple::Opened {
                screen: "partners.list".into(),
                count: 2,
            },
            simple::Opened {
                screen: "workspace.modules".into(),
                count: 1,
            },
        ]
    );
    assert_eq!(
        simple::opened_by(&handle, &other).await?,
        Vec::new(),
        "another person does not have this number"
    );
    Ok(())
}

#[tokio::test]
async fn a_persons_stars_follow_them_and_are_copied_only_once() -> Result<()> {
    let (_db, handle) = workspace().await?;
    identity::migrate(&handle).await?;
    let person = xlarge_platform::ids::new_id();
    let other = xlarge_platform::ids::new_id();

    assert_eq!(simple::stars_of(&handle, &person).await?, None);
    assert_eq!(simple::keep(&handle, "portal:subject", &[]).await?, None);

    let first = vec![
        "screen:partners.list".into(),
        "partners.list".into(),
        "not a screen".into(),
        "shell.dashboard".into(),
    ];
    assert_eq!(
        simple::keep(&handle, &person, &first).await?,
        Some(vec!["partners.list".into(), "shell.dashboard".into()])
    );
    assert_eq!(
        simple::stars_of(&handle, &person).await?,
        Some(vec!["partners.list".into(), "shell.dashboard".into()])
    );
    // A row, even an empty one, is not "none yet".
    assert_eq!(simple::keep(&handle, &person, &[]).await?, Some(Vec::new()));
    assert_eq!(simple::stars_of(&handle, &person).await?, Some(Vec::new()));
    assert_eq!(simple::stars_of(&handle, &other).await?, None);

    let mut many = Vec::new();
    for n in 0..=simple::STAR_LIMIT {
        many.push(format!("m.s{n}"));
    }
    let kept = simple::keep(&handle, &person, &many).await?.expect("kept");
    assert_eq!(kept.len(), simple::STAR_LIMIT);
    assert_eq!(kept.first().map(String::as_str), Some("m.s1"));
    let last = format!("m.s{}", simple::STAR_LIMIT);
    assert_eq!(kept.last().map(String::as_str), Some(last.as_str()));
    Ok(())
}

#[tokio::test]
async fn a_new_person_is_shown_the_tour_once_and_someone_already_here_is_not() -> Result<()> {
    let (_db, handle) = workspace().await?;
    identity::migrate(&handle).await?;
    let fresh = identity::create_user(
        &handle,
        identity::NewUser {
            email: "new@acme.test".into(),
            name: "New".into(),
            role: identity::Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    assert!(simple::tour_due(&handle, &fresh.id).await?);
    assert!(!simple::note_tour(&handle, "portal:subject").await?);
    assert!(!simple::tour_due(&handle, "portal:subject").await?);
    assert!(simple::note_tour(&handle, &fresh.id).await?);
    assert!(!simple::tour_due(&handle, &fresh.id).await?);
    identity::delete_account(&handle, &fresh.id).await?;
    assert!(
        simple::tour_due(&handle, &fresh.id).await?,
        "erasure takes the mark with the person"
    );

    // An upgrade from before the tour marks whoever already has an account.
    // Someone invited afterwards is shown it once.
    xlarge_platform::schema::carried_before(&handle, &["identity".into()]).await?;
    let present = identity::create_user(
        &handle,
        identity::NewUser {
            email: "here@acme.test".into(),
            name: "Here".into(),
            role: identity::Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    identity::migrate(&handle).await?;
    assert!(!simple::tour_due(&handle, &present.id).await?);
    let invited = identity::create_user(
        &handle,
        identity::NewUser {
            email: "later@acme.test".into(),
            name: "Later".into(),
            role: identity::Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    assert!(simple::tour_due(&handle, &invited.id).await?);
    Ok(())
}
