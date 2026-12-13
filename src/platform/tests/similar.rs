//! Search by meaning's stored vectors (spec 148, part E): `.similar` finds the
//! record nearest another, and a changed model marks every row for a pass while
//! a search made by the new model skips the rows still on the old one.

use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::help::{Embedder, ModelId, Nearness};
use xlarge_platform::similar::{self, Source};
use xlarge_platform::tenant::{self, NewTenant};

/// A model with no candle in it: what a text says decides its two numbers.
struct Stand {
    name: &'static str,
    revision: &'static str,
}

impl Embedder for Stand {
    fn embed(&self, text: &str) -> Result<Vec<Nearness>> {
        Ok(self.vector(text))
    }

    fn model(&self) -> ModelId {
        ModelId::new(self.name, self.revision, 2)
    }

    fn embed_many(&self, texts: &[&str]) -> Result<Vec<Vec<Nearness>>> {
        Ok(texts.iter().map(|text| self.vector(text)).collect())
    }
}

impl Stand {
    fn vector(&self, text: &str) -> Vec<Nearness> {
        let text = text.to_lowercase();
        if text.contains("alpha") {
            vec![1.0, 0.0]
        } else if text.contains("alpine") {
            vec![0.95, 0.31]
        } else if text.contains("beta") {
            vec![0.0, 1.0]
        } else {
            vec![0.5, 0.5]
        }
    }
}

fn a() -> Stand {
    Stand {
        name: "stand-in",
        revision: "1",
    }
}

fn b() -> Stand {
    Stand {
        name: "stand-in",
        revision: "2",
    }
}

async fn seeded() -> (Db, Ctx, Vec<String>) {
    let db = Db::in_memory().await.expect("a database");
    tenant::create(
        &db,
        NewTenant {
            key: "similar".into(),
            name: "Similar".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await
    .expect("a workspace");
    let server = db
        .tenant_as_server(&TenantId::parse("similar").expect("a key"))
        .await
        .expect("the server's own handle");
    similar::migrate(&server).await.expect("the vector table");
    let ctx = Ctx::system(&db, &Store::in_memory(), "similar")
        .await
        .expect("a context");
    let mut ids = Vec::new();
    for (name, city) in [
        ("Alpha Roasters", "Istanbul"),
        ("Alpine Roasters", "Ankara"),
        ("Beta Bakery", "Izmir"),
    ] {
        let mut response = ctx
            .handle()
            .conn()
            .query("CREATE partner SET name = $name, city = $city")
            .bind(("name", name.to_string()))
            .bind(("city", city.to_string()))
            .await
            .expect("a seed");
        let rows: Vec<serde_json::Value> = response.take(0).expect("rows");
        ids.push(
            rows[0]["id"]
                .as_str()
                .expect("an id")
                .trim_start_matches("partner:")
                .to_string(),
        );
    }
    (db, ctx, ids)
}

fn source() -> Source {
    Source {
        module: "partners".into(),
        table: "partner".into(),
        display: "name".into(),
        description: Some("city".into()),
    }
}

#[tokio::test]
async fn the_nearest_record_is_the_one_the_vectors_say() -> Result<()> {
    let (_db, ctx, ids) = seeded().await;
    let source = source();
    for id in &ids {
        similar::index_record_with(ctx.handle(), &source, &a(), id).await?;
    }
    let found = similar::nearest(&ctx, &source, &a(), &[ids[0].clone()], 2).await?;
    let found: Vec<&str> = found.iter().filter_map(|row| row["id"].as_str()).collect();
    assert_eq!(found, [ids[1].as_str(), ids[2].as_str()], "{found:?}");
    Ok(())
}

#[tokio::test]
async fn a_changed_model_marks_every_row_and_search_skips_the_old_ones_until_done() -> Result<()> {
    let (_db, ctx, ids) = seeded().await;
    let source = source();
    for id in &ids {
        similar::index_record_with(ctx.handle(), &source, &a(), id).await?;
    }
    // The new model has made no vector yet: nothing is compared, and the
    // record is still found by its words elsewhere.
    let skipped = similar::nearest(&ctx, &source, &b(), &[ids[0].clone()], 2).await?;
    assert!(skipped.is_empty(), "{skipped:?}");

    // The background pass finds all three rows of the old model and makes
    // them again.
    let made = similar::reindex_source_with(ctx.handle(), &source, &b(), 2).await?;
    assert_eq!(made, 3);
    let found = similar::nearest(&ctx, &source, &b(), &[ids[0].clone()], 2).await?;
    assert_eq!(
        found.first().and_then(|row| row["id"].as_str()),
        Some(ids[1].as_str())
    );
    Ok(())
}

/// Two indexers that both find no row must leave one vector, not a failed create.
#[tokio::test]
async fn two_indexers_of_one_new_record_leave_one_vector() -> Result<()> {
    let (_db, ctx, ids) = seeded().await;
    let id = ids[0].clone();
    let mut joins = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let handle = ctx.handle().clone();
        let source = source();
        let id = id.clone();
        joins.spawn(async move { similar::index_record_with(&handle, &source, &a(), &id).await });
    }
    let mut failed = Vec::new();
    while let Some(joined) = joins.join_next().await {
        if let Err(err) = joined.expect("a task") {
            failed.push(err.code);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
    let mut response = ctx
        .handle()
        .conn()
        .query(
            "SELECT text_hash FROM meaning_vector
             WHERE source = 'partners' AND record::id(record) = $id",
        )
        .bind(("id", id))
        .await?;
    let rows: Vec<serde_json::Value> = response.take(0)?;
    assert_eq!(rows.len(), 1, "{rows:?}");
    Ok(())
}
