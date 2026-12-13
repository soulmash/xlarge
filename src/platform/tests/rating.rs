//! A rating link records one score and stores nothing of who gave it (spec 178).

use std::path::Path;

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, Handle, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, digest_of};
use xlarge_platform::page::Page;
use xlarge_platform::rating::{self, Ask, Outcome};
use xlarge_platform::tenant::{self, NewTenant};

async fn ready() -> Result<(Db, Ctx)> {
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
    let ctx = Ctx::system(&db, &Store::in_memory(), "acme").await?;
    Ok((db, ctx))
}

fn ask(record: &str) -> Ask {
    Ask {
        kind: "order".into(),
        record: record.into(),
        address: "guest@example.com".into(),
    }
}

async fn mail_bodies(handle: &Handle) -> Result<Vec<String>> {
    let mut response = handle
        .conn()
        .query("SELECT body FROM mail WHERE kind = 'rating'")
        .await
        .map_err(xlarge_platform::error::AppError::from)?;
    let rows: Vec<serde_json::Value> = response.take(0)?;
    Ok(rows
        .iter()
        .filter_map(|row| row.get("body").and_then(|body| body.as_str()))
        .map(str::to_string)
        .collect())
}

fn secret_in(body: &str) -> String {
    body.lines()
        .find_map(|line| {
            let rest = line.split("/rate/").nth(1)?;
            rest.split('/').next().map(str::to_string)
        })
        .expect("a rating link")
}

#[tokio::test]
async fn a_link_records_one_score_and_a_second_open_does_not() -> Result<()> {
    let (_db, ctx) = ready().await?;
    let made = rating::ask_at(&ctx, ask("ord-1"), "https://acme.example").await?;
    let bodies = mail_bodies(ctx.handle()).await?;
    assert_eq!(bodies.len(), 1);
    let secret = secret_in(&bodies[0]);
    assert!(bodies[0].contains(&format!("/rate/{secret}/1")));
    assert!(bodies[0].contains(&format!("/rate/{secret}/5")));
    assert!(!serde_json::to_string(&made).unwrap().contains(&secret));

    let mut stored = ctx
        .handle()
        .conn()
        .query("SELECT token_hash, kind, ref, used FROM rating_invite")
        .await?;
    let invites: Vec<serde_json::Value> = stored.take(0)?;
    let as_text = serde_json::to_string(&invites).unwrap();
    assert!(!as_text.contains(&secret), "{as_text}");
    assert_eq!(
        invites[0]["token_hash"].as_str(),
        Some(digest_of(&secret).as_str())
    );
    assert_eq!(invites[0]["used"].as_bool(), Some(false));

    assert_eq!(rating::open(ctx.handle(), &secret, 5).await?, Outcome::Kept);
    assert_eq!(
        rating::open(ctx.handle(), &secret, 1).await?,
        Outcome::Again
    );
    assert_eq!(
        rating::open(ctx.handle(), "no-such-token", 5).await?,
        Outcome::Missing
    );
    let listed = rating::report(ctx.handle(), &Page::default()).await?;
    assert_eq!(listed.rows.len(), 1);
    assert_eq!(listed.rows[0].record, "ord-1");
    assert_eq!(listed.rows[0].count, 1);
    assert_eq!(listed.rows[0].average, "5.0");

    let again = rating::ask_at(&ctx, ask("ord-1"), "https://acme.example").await?;
    assert_ne!(again.id, made.id);
    let bodies = mail_bodies(ctx.handle()).await?;
    assert_eq!(bodies.len(), 2);
    let other = bodies
        .iter()
        .map(|body| secret_in(body))
        .find(|found| found != &secret)
        .expect("a second link");
    assert_eq!(rating::open(ctx.handle(), &other, 4).await?, Outcome::Kept);
    let listed = rating::report(ctx.handle(), &Page::default()).await?;
    assert_eq!(listed.rows.len(), 1);
    assert_eq!(listed.rows[0].count, 2);
    assert_eq!(listed.rows[0].average, "4.5");
    Ok(())
}

#[tokio::test]
async fn a_bad_record_or_address_is_refused_before_anything_is_kept() -> Result<()> {
    let (_db, ctx) = ready().await?;
    for (kind, record) in [("Lead", "ord-1"), ("order", "has space"), ("", "ord-1")] {
        let err = rating::ask_at(
            &ctx,
            Ask {
                kind: kind.into(),
                record: record.into(),
                address: "guest@example.com".into(),
            },
            "https://acme.example",
        )
        .await
        .expect_err("refused");
        assert_eq!(err.code, "rating.not_a_record");
    }
    let err = rating::ask_at(
        &ctx,
        Ask {
            kind: "order".into(),
            record: "ord-1".into(),
            address: "not-an-email".into(),
        },
        "https://acme.example",
    )
    .await
    .expect_err("address");
    assert_eq!(err.code, "field.not_an_email");
    assert_eq!(err.field.as_deref(), Some("address"));
    let err = rating::ask_at(&ctx, ask("ord-1"), "notaurl")
        .await
        .expect_err("base");
    assert_eq!(err.code, "rating.no_address");
    let mut stored = ctx
        .handle()
        .conn()
        .query("SELECT id FROM rating_invite")
        .await?;
    let invites: Vec<serde_json::Value> = stored.take(0)?;
    assert!(invites.is_empty());
    match xlarge_platform::mail::address_of(ctx.tenant()) {
        None => {
            let err = rating::ask(&ctx, ask("ord-1"))
                .await
                .expect_err("no address");
            assert_eq!(err.code, "rating.no_address");
        }
        Some(base) => {
            let made = rating::ask(&ctx, ask("ord-2")).await?;
            let bodies = mail_bodies(ctx.handle()).await?;
            assert!(
                bodies
                    .iter()
                    .any(|body| body.contains(&format!("{base}/rate/"))),
                "{made:?} {bodies:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn the_invite_is_secret_and_the_score_is_readable() {
    let schema = identity::SCHEMA;
    let start = schema
        .find("DEFINE TABLE OVERWRITE rating_invite")
        .expect("rating_invite");
    // The invite and the score share this section. The next comment is the
    // next section, so a later table is not read as part of either.
    let table = schema[start..]
        .split("\n-- ")
        .next()
        .expect("the rating section")
        .to_ascii_lowercase();
    assert!(table.contains("permissions none"), "{table}");
    assert!(table.contains("permissions for select full"), "{table}");
    assert!(table.contains("token_hash"));
    for word in [
        "ip",
        "peer",
        "visitor",
        "user_agent",
        "remote_addr",
        "forwarded",
    ] {
        assert!(!table.contains(word), "{word} in {table}");
    }
}

#[test]
fn the_public_page_is_not_given_the_connection() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../apps/server/src/rating_page.rs");
    let source =
        std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
    for word in ["ConnectInfo", "SocketAddr", "client_header", "x-forwarded"] {
        assert!(!source.contains(word), "{word} is named in the page");
    }
}
