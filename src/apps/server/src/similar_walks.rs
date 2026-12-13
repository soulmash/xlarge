//! `.similar` through the product's own door (spec 148, part E): the nearest
//! seeded records come back as a report surface, and the model is told only
//! done, an `@r` reference and a count.

#![cfg(test)]

use std::sync::{Arc, Mutex};

use xlarge_platform::agents::provider::{Asked, Line, Reply, Scripted};
use xlarge_platform::agents::turn::{self, Outcome};
use xlarge_platform::context::Ctx;
use xlarge_platform::error::Result;
use xlarge_platform::help::{Embedder, ModelId, Nearness};

use crate::walk_helpers::{Fixture, ready};

/// A stand-in with no candle in it: what a text says decides its three
/// numbers. The same in every test of this file, set once for the process.
struct Stand;

impl Embedder for Stand {
    fn embed(&self, text: &str) -> Result<Vec<Nearness>> {
        Ok(self.vector(text))
    }

    fn model(&self) -> ModelId {
        ModelId::new("stand-in", "1", 3)
    }

    fn embed_many(&self, texts: &[&str]) -> Result<Vec<Vec<Nearness>>> {
        Ok(texts.iter().map(|text| self.vector(text)).collect())
    }
}

impl Stand {
    fn vector(&self, text: &str) -> Vec<Nearness> {
        let text = text.to_lowercase();
        if text.contains("alpha") {
            vec![1.0, 0.0, 0.0]
        } else if text.contains("alpine") {
            vec![0.95, 0.31, 0.0]
        } else if text.contains("beta") {
            vec![0.0, 1.0, 0.0]
        } else {
            vec![0.0, 0.0, 1.0]
        }
    }
}

fn understanding() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        xlarge_platform::similar::understand(Arc::new(Stand));
    });
}

async fn call(
    fixture: &Fixture,
    token: &str,
    action: &str,
    context: serde_json::Value,
) -> serde_json::Value {
    let (status, answer) = fixture
        .post(
            serde_json::json!({ "surfaceId": "", "action": action, "context": context }),
            Some(token),
        )
        .await;
    assert_eq!(status, 200, "{action}: {answer}");
    answer
}

/// Three partners, each created through its own action, so the hook that
/// keeps a vector current runs exactly as it does in the product.
async fn seeded() -> (Fixture, String) {
    understanding();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let mut ids = Vec::new();
    for (name, city) in [
        ("Alpha Roasters", "Istanbul"),
        ("Alpine Roasters", "Ankara"),
        ("Beta Bakery", "Izmir"),
    ] {
        let partner = call(
            &fixture,
            &owner,
            "partners.create",
            serde_json::json!({ "name": name, "kind": "customer", "city": city }),
        )
        .await;
        ids.push(partner["id"].as_str().expect("an id").to_string());
    }
    (fixture, ids[0].clone())
}

#[tokio::test]
async fn similar_answers_the_nearest_records_as_the_report_surface() {
    let (fixture, alpha) = seeded().await;
    let owner = fixture.owner().await;
    let answer = call(
        &fixture,
        &owner,
        "partners.similar",
        serde_json::json!({ "of": alpha, "limit": 2 }),
    )
    .await;
    assert_eq!(answer["surface"], "report", "{answer}");
    assert_eq!(answer["view"], "table");
    assert_eq!(answer["count"], 2);
    let rows = answer["rows"].as_array().expect("rows");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["name"], "Alpine Roasters", "{answer}");
    assert_eq!(rows[1]["name"], "Beta Bakery", "{answer}");
    assert!(
        !answer["columns"].as_array().expect("columns").is_empty(),
        "{answer}"
    );
}

#[tokio::test]
async fn a_report_result_set_can_be_handed_to_the_similar_tool() {
    let (fixture, _alpha) = seeded().await;
    let owner = fixture.owner().await;
    let report = call(
        &fixture,
        &owner,
        "report.run",
        serde_json::json!({
            "source": "partners",
            "columns": ["name"],
            "limit": 1,
        }),
    )
    .await;
    let rows = report["rows"].clone();
    assert_eq!(rows.as_array().map(Vec::len), Some(1), "{report}");
    let answer = call(
        &fixture,
        &owner,
        "partners.similar",
        serde_json::json!({ "of": rows, "limit": 2 }),
    )
    .await;
    assert_eq!(answer["surface"], "report", "{answer}");
    assert_eq!(answer["count"], 2);
}

#[tokio::test]
async fn the_model_is_told_only_done_its_result_set_and_a_count() {
    let (fixture, alpha) = seeded().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "agents.set_model",
        serde_json::json!({ "place": "local", "endpoint": "in-the-building", "model": "scripted" }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "agents.lend",
        serde_json::json!({ "rights": "agents.reading" }),
    )
    .await;

    let told: Arc<Mutex<Option<serde_json::Value>>> = Arc::default();
    let seen = told.clone();
    let first: Line = Box::new(move |_| {
        Reply::calling(
            "partners.similar",
            serde_json::json!({ "of": alpha.clone(), "limit": 2 }),
        )
    });
    let second: Line = Box::new(move |asked: &Asked| {
        *seen.lock().expect("the told slot") = asked.last_told().cloned();
        Reply::saying("done")
    });
    let provider = Scripted::answering(vec![first, second]);

    let registry = crate::modules::registry().expect("a registry");
    let ctx = Ctx::open(&fixture.db, &fixture.files, "acme", &owner)
        .await
        .expect("the owner's session");
    let answered = turn::ask(
        &registry,
        &ctx,
        &provider,
        "find partners like this one",
        "agents.reading",
    )
    .await
    .expect("an answer");

    let Outcome::Done { answer } = &answered.steps[0].outcome else {
        panic!("the similar tool was not done: {:?}", answered.steps[0]);
    };
    assert_eq!(answer["surface"], "report");
    assert_eq!(answer["rows"].as_array().map(Vec::len), Some(2));
    let told = told
        .lock()
        .expect("the told slot")
        .clone()
        .expect("the model was told something");
    assert_eq!(told["done"], "@r1", "{told}");
    assert_eq!(told["records"], 2, "{told}");
    assert_eq!(
        told.as_object()
            .map(|map| map.keys().cloned().collect::<Vec<_>>()),
        Some(vec!["done".into(), "records".into()]),
        "{told}"
    );
    let text = told.to_string();
    assert!(
        !text.contains("Alpine"),
        "a value reached the model: {text}"
    );
    assert!(
        !text.contains("Ankara"),
        "a value reached the model: {text}"
    );
}
