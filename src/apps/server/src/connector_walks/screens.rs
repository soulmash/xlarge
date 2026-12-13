//! A screen an outside agent opens shows no more than the tools it may call:
//! what `screen.open` answers a connector goes through the mask a tool's
//! answer goes through, at the same level (spec 211 §6 and §9).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use xlarge_platform::agents::Level;
use xlarge_platform::context::Ctx;
use xlarge_platform::registry::{ActionKind, ActionResult, Registry};

use super::*;
use crate::{mcp, modules};

/// The A2UI message a `screen_open` answer carries, or nothing when it was
/// refused.
fn message_of(answer: &Value) -> Option<Vec<Value>> {
    let content = answer["result"]["content"].as_array()?;
    let text = content
        .iter()
        .find(|item| item["type"] == "resource")?
        .pointer("/resource/text")?
        .as_str()?;
    serde_json::from_str(text).ok()
}

/// The data model of a drawn screen.
fn model_of(messages: &[Value]) -> Value {
    messages
        .iter()
        .find_map(|message| message.get("updateDataModel")?.get("value").cloned())
        .unwrap_or_else(|| panic!("the screen has no data model: {messages:?}"))
}

/// One screen about one record, opened by a program over `/mcp`.
async fn opened(fixture: &Fixture, access: &str, surface: &str, record: &str) -> Value {
    let (status, _, answer) = speak(
        fixture,
        Some(access),
        "tools/call",
        json!({ "name": mcp::SCREEN_OPEN_TOOL,
                "arguments": { "surface": surface, "record": record } }),
        true,
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    let messages = message_of(&answer).unwrap_or_else(|| panic!("{surface}: {answer}"));
    json!(messages)
}

/// **The run's screen shows an outside agent no salary**, as `payroll_run`
/// shows it none; and whole where the owner said whole.
#[tokio::test]
async fn a_connector_opening_the_payroll_run_sees_the_salary_fields_masked() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let run = a_worked_run(&fixture, &owner).await;
    let connected = connect(&fixture, &owner).await;
    let drawn = opened(&fixture, &connected.access, "payroll.run", &run).await;
    let model = model_of(drawn.as_array().expect("messages"));
    let line = &model["run"]["items"][0];
    for field in ["gross", "net", "totalPay", "incomeTax", "employerCost"] {
        assert_eq!(line[field], "[masked]", "{field}: {model}");
    }
    assert_eq!(model["run"]["net"], "[masked]", "{model}");
    assert_eq!(model["run"]["month"], "2026-03", "{model}");
    assert_eq!(line["employeeName"], "Ayla Payroll", "{model}");
    assert!(!drawn.to_string().contains("40000"), "{drawn}");

    set_level(&fixture, &owner, "full").await;
    let whole = opened(&fixture, &connected.access, "payroll.run", &run).await;
    assert!(whole.to_string().contains("40000"), "{whole}");
}

/// **A person's card shows an outside agent no phone number**, as
/// `employees_get` shows it none, while their own session reads it.
#[tokio::test]
async fn a_connector_opening_an_employees_card_sees_the_phone_masked() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let (status, made) = call(
        &fixture,
        &owner,
        "employees.create",
        json!({ "name": "Ayla Card", "phone": "+90 532 111 22 33" }),
    )
    .await;
    assert_eq!(status, 200, "{made}");
    let id = made["id"].as_str().expect("an id");
    let connected = connect(&fixture, &owner).await;
    let drawn = opened(&fixture, &connected.access, "employees.card", id).await;
    let text = drawn.to_string();
    assert!(text.contains("Ayla Card"), "{text}");
    assert!(text.contains("[masked]"), "{text}");
    assert!(!text.contains("111 22 33"), "{text}");
    let (_, own) = call(&fixture, &owner, "employees.get", json!({ "id": id })).await;
    assert_eq!(own["phone"], "+90 532 111 22 33", "{own}");
}

/// **An incident's screen shows an outside agent no health field at any
/// level**, "whole" included, and not whether there was one.
#[tokio::test]
async fn a_connector_opening_an_incident_sees_the_health_fields_masked_at_every_level() {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let (status, reported) = call(
        &fixture,
        &owner,
        "ohs.report",
        json!({ "kind": "injury", "occurredAt": "2020-03-04T10:30",
                "what": "A pallet slipped", "hurtOther": "A visiting driver",
                "injury": "A crushed left thumb" }),
    )
    .await;
    assert_eq!(status, 200, "{reported}");
    let id = reported["id"].as_str().expect("an id");
    let (status, named) = call(
        &fixture,
        &owner,
        "ohs.add_health_reader",
        json!({ "person": "owner@example.com" }),
    )
    .await;
    assert_eq!(status, 200, "{named}");
    let connected = connect(&fixture, &owner).await;
    for level in ["masked", "full"] {
        set_level(&fixture, &owner, level).await;
        let drawn = opened(&fixture, &connected.access, "ohs.incident", id).await;
        let text = drawn.to_string();
        assert!(text.contains("A pallet slipped"), "{level}: {text}");
        assert!(
            !text.contains("crushed") && !text.contains("visiting driver"),
            "{level}: {text}"
        );
        for field in ["injury", "hurtOther", "hurtEmployee"] {
            assert!(
                text.contains(&format!("\"{field}\":\"[masked]\"")),
                "{level} {field}: {text}"
            );
        }
    }
}

/// What every read of the planted build answers: one row holding every field
/// any tool of this build masks, each with a value that names it.
static PLANTED: OnceLock<Value> = OnceLock::new();

fn planted(_: Ctx, _: Value) -> ActionResult {
    Box::pin(async { Ok(PLANTED.get().cloned().unwrap_or_default()) })
}

/// This build with every read answering [`PLANTED`]: the same actions,
/// screens, masks and lendings, and nothing that depends on a record being
/// there. Writes stay as they are; opening a screen makes none.
fn planted_build() -> Registry {
    let real = modules::registry().expect("a registry");
    let mut registry = Registry::new().with_read_deadline(xlarge_platform::db::TEST_BUDGET);
    registry
        .add(real.iter().cloned().map(|mut def| {
            if def.kind == ActionKind::Read {
                def.handler = planted;
            }
            def
        }))
        .expect("the actions");
    let platform = xlarge_platform::manifest().expect("the platform's manifest");
    for manifest in
        std::iter::once(platform).chain(modules::manifests().expect("the modules' manifests"))
    {
        registry.declare_special(&manifest.personal);
        registry
            .mask_outside(&manifest.key, &manifest.agent.masked_outside)
            .expect("the marks");
        for policy in &manifest.read_policies {
            registry.guard_reads(policy).expect("a policy");
        }
    }
    registry.lend_reading().expect("the reading set");
    registry
        .declare_screens(real.screens().cloned().collect())
        .expect("the screens");

    let mut fields: BTreeSet<String> = BTreeSet::from(["apiKey".to_string()]);
    for def in registry.iter() {
        fields.extend(registry.guarded_fields(def.name));
        fields.extend(def.personal.iter().map(|field| field.to_string()));
        fields.extend(registry.masked_outside(def.name).iter().cloned());
    }
    fields.extend(registry.special_fields().iter().map(|(f, _)| f.clone()));
    let mut row = serde_json::Map::new();
    for field in fields {
        row.insert(field.clone(), json!(format!("planted {field}.")));
    }
    row.insert("id".into(), json!("one"));
    let _ = PLANTED.set(json!({ "rows": [row] }));
    registry
}

/// What each key of a screen's data model was read with, as the door reads
/// it: the screen with its fills, its query, its other reads, its pickers.
fn reads_of(surface: &str, ctx: &Ctx) -> BTreeMap<String, String> {
    let def = xlarge_catalog::SurfaceDef::parse(modules::surface(surface).expect("a screen"))
        .expect("a screen's definition");
    let def = modules::filled(def, Some(ctx)).expect("a filled screen");
    let mut reads = BTreeMap::new();
    for picker in def.pickers() {
        reads.insert(picker.key, picker.from);
    }
    for read in def.query.iter().chain(&def.reads) {
        reads.insert(read.key().to_string(), read.action.clone());
    }
    reads
}

/// **No field a tool masks is on a screen**, whichever screen: every screen
/// of the build is opened as an outside agent opens it, and each thing in its
/// data model is what the tool that reads it answers that same agent.
#[tokio::test]
async fn every_screen_shows_an_outside_agent_what_its_tools_show_it() {
    every_screen_at(Level::Masked).await;
}

/// The same where the owner said whole: a secret and a special field are
/// still on no screen.
#[tokio::test]
async fn every_screen_shows_an_outside_agent_what_its_tools_show_it_at_whole() {
    every_screen_at(Level::Full).await;
}

async fn every_screen_at(level: Level) {
    offered();
    let fixture = ready().await;
    let owner = fixture.owner().await;
    open_it(&fixture, &owner).await;
    let connected = connect(&fixture, &owner).await;
    let ctx = Ctx::open(
        &fixture.db,
        &fixture.files,
        fixture.tenant.as_str(),
        &connected.access,
    )
    .await
    .expect("the connector's context");
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let tools = mcp::Tools::new(planted_build());
    let ask = async |name: &str, arguments: Value| {
        // The hour's calls are another walk's (`connector_rate_walks.rs`).
        handle
            .conn()
            .query("DELETE lending_use")
            .await
            .expect("a query")
            .check()
            .expect("a fresh hour");
        tools
            .answer(
                &mcp::Caller::Connector { ctx: &ctx, level },
                &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                         "params": { "name": name, "arguments": arguments } }),
            )
            .await
            .expect("an answer")
    };

    let mut told: BTreeMap<String, Value> = BTreeMap::new();
    let mut drawn: BTreeSet<String> = BTreeSet::new();
    let mut wrong: Vec<String> = Vec::new();
    for screen in tools.registry.screens() {
        let mut arguments = json!({ "surface": screen.id });
        if screen.needs_record {
            arguments["record"] = json!("one");
        }
        let answer = ask(mcp::SCREEN_OPEN_TOOL, arguments).await;
        let Some(messages) = message_of(&answer) else {
            assert_eq!(answer["result"]["isError"], true, "{answer}");
            continue;
        };
        drawn.insert(screen.id.clone());
        let model = model_of(&messages);
        let reads = reads_of(&screen.id, &ctx);
        for (key, shown) in model.as_object().expect("a model") {
            if key.starts_with('_') {
                // The door's own: no fingerprint of an unmasked answer.
                if !shown["seen"].is_null() {
                    wrong.push(format!("{}: {key} carries what was seen", screen.id));
                }
                continue;
            }
            let action = reads
                .get(key)
                .unwrap_or_else(|| panic!("{}: nothing reads {key}", screen.id));
            if !told.contains_key(action) {
                let answer = ask(&action.replace('.', "_"), json!({})).await;
                assert_eq!(answer["result"]["isError"], false, "{action}: {answer}");
                told.insert(
                    action.clone(),
                    answer["result"]["structuredContent"]["data"]["rows"].clone(),
                );
            }
            if *shown != told[action] {
                wrong.push(format!("{}: {key}, read by {action}", screen.id));
            }
        }
        // Nor anywhere else in the message, for what no tool shows.
        let text = json!(messages).to_string();
        let never = tools
            .registry
            .special_fields()
            .iter()
            .map(|(f, _)| f.as_str());
        for field in never.chain(["apiKey"]) {
            if text.contains(&format!("planted {field}.")) {
                wrong.push(format!("{}: {field} in clear", screen.id));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{level:?}: {} parts of {} screens show more than the tool does:\n{}",
        wrong.len(),
        drawn.len(),
        wrong.join("\n")
    );
    for named in ["payroll.run", "employees.card", "ohs.incident"] {
        assert!(drawn.contains(named), "{named} was not drawn: {drawn:?}");
    }
}
