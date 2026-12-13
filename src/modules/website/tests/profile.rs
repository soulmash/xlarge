//! A member's public profile is off until they turn it on (spec 178).

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use xlarge_module_website::profile::{self, ProfileSet};
use xlarge_module_website::standing::{self, Standing, StandingBook};
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::identity::{self, NewUser, Role};

struct Book;

impl StandingBook for Book {
    fn of<'a>(
        &'a self,
        handle: &'a Handle,
        id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Standing>> + Send + 'a>> {
        let _ = (handle, id);
        Box::pin(async move {
            Ok(Standing {
                joined: "2026-03-01T09:00:00Z".into(),
                points: 17,
                badges: vec!["Guide".into(), "Helper".into()],
            })
        })
    }
}

fn install() {
    static BOOK: Book = Book;
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| standing::wire(&BOOK));
}

async fn ready() -> Result<(Db, Handle)> {
    install();
    let db = Db::in_memory().await?;
    xlarge_platform::tenant::migrate(&db).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    xlarge_module_website::migrate(&handle).await?;
    Ok((db, handle))
}

async fn member(handle: &Handle, email: &str, name: &str) -> Result<String> {
    let user = identity::create_user(
        handle,
        NewUser {
            email: email.into(),
            name: name.into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    Ok(user.id)
}

#[tokio::test]
async fn a_profile_is_public_only_when_the_member_turns_it_on() -> Result<()> {
    let (_db, handle) = ready().await?;
    let id = member(&handle, "ada@example.com", "<b>Ada</b>").await?;
    let hidden = profile::set(
        &handle,
        &id,
        ProfileSet {
            published: false,
            picture: Some("/ada.png".into()),
            version: None,
        },
    )
    .await?;
    assert!(!hidden.published);
    assert_eq!(hidden.picture.as_deref(), Some("/ada.png"));
    assert!(profile::open(&handle, &id).await?.is_none());
    let shown = profile::set(
        &handle,
        &id,
        ProfileSet {
            published: true,
            picture: None,
            version: Some(hidden.version),
        },
    )
    .await?;
    assert!(shown.published);
    assert_eq!(shown.picture.as_deref(), Some("/ada.png"));
    let member = profile::open(&handle, &id).await?.expect("on");
    assert_eq!(member.name, "<b>Ada</b>");
    assert_eq!(member.joined, "2026-03-01");
    assert_eq!(member.points, 17);
    assert_eq!(
        member.badges,
        vec!["Guide".to_string(), "Helper".to_string()]
    );
    let html = profile::page("en", &member);
    assert!(html.contains("&lt;b&gt;Ada&lt;/b&gt;"));
    assert!(html.contains("Karma 17"));
    assert!(html.contains("Joined 2026-03-01"));
    assert!(html.contains("<li>Guide</li>"));
    assert!(!html.contains("<b>Ada</b>"));
    let stale = profile::set(
        &handle,
        &id,
        ProfileSet {
            published: false,
            picture: None,
            version: Some(hidden.version),
        },
    )
    .await
    .expect_err("the first version is spent");
    assert_eq!(stale.code, "website.stale");
    Ok(())
}

#[tokio::test]
async fn a_picture_is_a_path_or_https_and_not_a_script() -> Result<()> {
    let (_db, handle) = ready().await?;
    let id = member(&handle, "bea@example.com", "Bea").await?;
    for picture in ["javascript:alert(1)", "http://example.com/a.png", "notaurl"] {
        let err = profile::set(
            &handle,
            &id,
            ProfileSet {
                published: true,
                picture: Some(picture.into()),
                version: None,
            },
        )
        .await
        .expect_err("a bad picture");
        assert_eq!(err.code, "website.bad_picture");
        assert_eq!(err.field.as_deref(), Some("picture"));
    }
    let saved = profile::set(
        &handle,
        &id,
        ProfileSet {
            published: true,
            picture: Some(" https://cdn.example/a.png ".into()),
            version: None,
        },
    )
    .await?;
    assert_eq!(saved.picture.as_deref(), Some("https://cdn.example/a.png"));
    let cleared = profile::set(
        &handle,
        &id,
        ProfileSet {
            published: true,
            picture: Some("  ".into()),
            version: Some(saved.version),
        },
    )
    .await?;
    assert!(cleared.picture.is_none());
    Ok(())
}
