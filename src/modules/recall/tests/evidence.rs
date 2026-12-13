//! A recall through the wired evidence (spec 108 decision 1, spec 207 step
//! 3.3): a stand-in vertical says which results a standard touched, whose
//! samples they were and which certificates their lots carry. The recall
//! freezes them, tells each customer once, and keeps its copy when the
//! vertical's answer changes. A real vertical's answer is that vertical's
//! own test.

mod world;

use std::sync::Mutex;

use serde::Deserialize;
use serde_json::json;
use surrealdb::types::SurrealValue;
use xlarge_module_recall::evidence::{self, Answer, Certificate, Evidence, Touched};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

use world::{call, customer, world};

/// What the stand-in knows: the lot whose results it answers, the results,
/// and the certificates by lot code.
struct Known {
    lot: String,
    touched: Vec<Touched>,
    certificates: Vec<Certificate>,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

struct StandIn;

fn known<T>(read: impl FnOnce(&Known) -> T, otherwise: T) -> T {
    match KNOWN.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        Some(known) => read(known),
        None => otherwise,
    }
}

impl Evidence for StandIn {
    fn touched<'a>(&'a self, _: &'a Ctx, lot: &'a str) -> Answer<'a, Vec<Touched>> {
        let found = known(
            |known| {
                if known.lot == lot {
                    known.touched.clone()
                } else {
                    Vec::new()
                }
            },
            Vec::new(),
        );
        Box::pin(async move { Ok(found) })
    }

    fn results_of<'a>(&'a self, _: &'a Ctx, _: &'a str) -> Answer<'a, Vec<String>> {
        Box::pin(async move { Ok(Vec::new()) })
    }

    fn certificates<'a>(&'a self, _: &'a Ctx, lot_code: &'a str) -> Answer<'a, Vec<Certificate>> {
        let found = known(
            |known| {
                known
                    .certificates
                    .iter()
                    .filter(|row| row.lot_code == lot_code)
                    .cloned()
                    .collect()
            },
            Vec::new(),
        );
        Box::pin(async move { Ok(found) })
    }
}

static STAND_IN: StandIn = StandIn;

fn result(test: &str, sample: &str, value: &str, customer: &str, name: &str) -> Touched {
    Touched {
        test: test.into(),
        sample_code: sample.into(),
        method_code: "TS-266".into(),
        parameter: "pH".into(),
        value_text: Some(value.into()),
        result_state: Some("approved".into()),
        used_on: "2026-10-20".into(),
        sample_lot: Some("B-7".into()),
        customer: Some(customer.into()),
        customer_name: Some(name.into()),
    }
}

#[derive(Debug, Deserialize, SurrealValue)]
struct Sent {
    address: Option<String>,
    about: String,
}

async fn sent(handle: &Handle) -> Result<Vec<Sent>> {
    let mut response = handle
        .conn()
        .query("SELECT address, about FROM mail WHERE kind = 'recall.notice' ORDER BY address")
        .await
        .map_err(AppError::from)?;
    response.take(0).map_err(AppError::from)
}

fn values(recall: &serde_json::Value) -> Vec<String> {
    let mut values: Vec<String> = recall["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .filter(|row| row["kind"] == "result")
        .map(|row| row["valueText"].as_str().expect("a value").to_string())
        .collect();
    values.sort_unstable();
    values
}

#[tokio::test]
async fn a_standards_recall_freezes_what_the_evidence_says_it_touched_and_tells_each_customer_once()
-> Result<()> {
    assert!(evidence::wire(&STAND_IN), "wired once");
    assert!(!evidence::wire(&STAND_IN), "and only once");
    let world = world().await?;
    let north = customer(&world.handle, "North Mill", "north@customer.example").await?;
    let south = customer(&world.handle, "South Mill", "south@customer.example").await?;
    *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Known {
        lot: world.standard.clone(),
        touched: vec![
            result("t1", "S-1", "7.1", &north, "North Mill"),
            result("t2", "S-2", "8.2", &south, "South Mill"),
            result("t3", "S-3", "7.4", &north, "North Mill"),
        ],
        certificates: vec![
            Certificate {
                id: "c1".into(),
                number: "COA-0001".into(),
                revision: 1,
                lot_code: "B-7".into(),
                day: "2026-10-21".into(),
            },
            Certificate {
                id: "c9".into(),
                number: "COA-0009".into(),
                revision: 1,
                lot_code: "OTHER".into(),
                day: "2026-10-21".into(),
            },
        ],
    });

    let opened = call(
        &world.manager,
        "recall.open",
        json!({ "lot": world.standard, "kind": "standard" }),
    )
    .await?;
    assert_eq!(opened["sourceCode"], "STD-1");
    let id = opened["id"].as_str().expect("id").to_string();
    assert_eq!(values(&opened), vec!["7.1", "7.4", "8.2"]);
    let certificates: Vec<&serde_json::Value> = opened["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["kind"] == "certificate")
        .collect();
    assert_eq!(certificates.len(), 1, "only the sampled lot's certificate");
    assert_eq!(certificates[0]["number"], "COA-0001");
    assert_eq!(certificates[0]["revision"], 1);
    assert_eq!(certificates[0]["lotCode"], world.lot_code);
    let notices = opened["notices"].as_array().expect("notices");
    assert_eq!(notices.len(), 2, "one notice per customer");
    assert!(notices.iter().all(|notice| notice["queued"] == true));

    let mut addresses: Vec<String> = sent(&world.handle)
        .await?
        .into_iter()
        .inspect(|mail| assert_eq!(mail.about, id))
        .filter_map(|mail| mail.address)
        .collect();
    addresses.sort();
    assert_eq!(
        addresses,
        vec![
            "north@customer.example".to_string(),
            "south@customer.example".to_string()
        ]
    );
    call(&world.manager, "recall.tell", json!({ "id": id })).await?;
    assert_eq!(
        sent(&world.handle).await?.len(),
        2,
        "a second tell sends nothing"
    );

    if let Some(known) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        for line in &mut known.touched {
            line.value_text = Some("9.9".into());
        }
    }
    let kept = call(&world.manager, "recall.recall", json!({ "id": id })).await?;
    assert_eq!(
        values(&kept),
        vec!["7.1", "7.4", "8.2"],
        "the recall keeps its copy"
    );
    let refused = world
        .handle
        .conn()
        .query("DELETE recall_finding")
        .await
        .map_err(AppError::from)?
        .check()
        .map_err(AppError::from)
        .expect_err("a frozen result was removed");
    assert_eq!(refused.code, "recall.kept", "{refused:?}");
    Ok(())
}
