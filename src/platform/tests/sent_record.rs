//! Part F of spec 148: the record a person opens under "what was sent to the
//! model" is the same ask the wire carried. One scripted model behind the
//! egress stand-in answers a tool call and then words, and every byte that
//! left is kept. No test calls the network.

use std::sync::{Arc, LazyLock, Mutex};

use futures::future::BoxFuture;
use xlarge_platform::agents::turn::{self, Answered};
use xlarge_platform::agents::{self, CompanyModel, LocalModel, Settings, Shape};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::egress::{self, Answer, Egress, Outgoing};
use xlarge_platform::error::Result;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::lending;
use xlarge_platform::manifest::LendsDecl;
use xlarge_platform::registry::{ActionDef, ActionKind, Registry};
use xlarge_platform::tenant::{self, NewTenant};

type Future<T> = BoxFuture<'static, Result<T>>;

/// Every byte that reached the wire, exactly as it was sent.
static WIRE: LazyLock<Mutex<Vec<Outgoing>>> = LazyLock::new(|| Mutex::new(Vec::new()));

fn configured() {
    agents::configure(Settings {
        sealing: None,
        cloud_closed: false,
        local: vec![LocalModel {
            name: "in-the-building".into(),
            base_url: "http://ollama.internal:11434/v1".into(),
            shape: Shape::Openai,
        }],
        company: Some(CompanyModel {
            url: "https://company.example/v1".into(),
            key: "sk-sent-record-test".into(),
            models: vec!["scripted".into()],
            max_tokens: 4000,
            max_input_tokens: 32000,
            budget: std::time::Duration::from_secs(5),
            asks_hour_person: 1000,
            asks_day_person: 10_000,
            asks_day_workspace: 10_000,
        }),
    });
    let resolve: egress::Resolve = Arc::new(|_host: String| -> Future<Vec<std::net::IpAddr>> {
        Box::pin(async { Ok(vec!["93.184.216.34".parse().expect("an address")]) })
    });
    let send: egress::Deliver = Arc::new(|outgoing: Outgoing| -> Future<Answer> {
        Box::pin(async move {
            WIRE.lock().expect("the wire").push(outgoing.clone());
            let body: serde_json::Value = serde_json::from_slice(&outgoing.body).expect("JSON");
            let messages = body["messages"].as_array().cloned().unwrap_or_default();
            let told = messages
                .iter()
                .rev()
                .find(|message| message["role"] == "tool")
                .and_then(|message| message["content"].as_str());
            let answer = match told {
                Some(_) => serde_json::json!({
                    "id": "chatcmpl-sent", "object": "chat.completion", "created": 1,
                    "model": "scripted",
                    "choices": [{ "index": 0, "finish_reason": "stop",
                        "message": { "role": "assistant", "content": "bitti" } }],
                    "usage": { "prompt_tokens": 5, "completion_tokens": 5, "total_tokens": 10 }
                }),
                None => {
                    let asked = messages
                        .iter()
                        .rev()
                        .find(|message| message["role"] == "user")
                        .and_then(|message| message["content"].as_str())
                        .unwrap_or_default();
                    serde_json::json!({
                        "id": "chatcmpl-sent", "object": "chat.completion", "created": 1,
                        "model": "scripted",
                        "choices": [{ "index": 0, "finish_reason": "tool_calls",
                            "message": { "role": "assistant", "content": null,
                                "tool_calls": [{
                                    "id": "call_1", "type": "function",
                                    "function": { "name": "records.list",
                                        "arguments": serde_json::json!({ "words": asked }).to_string() }
                                }] } }],
                        "usage": { "prompt_tokens": 5, "completion_tokens": 5, "total_tokens": 10 }
                    })
                }
            };
            Ok(Answer {
                status: 200,
                body: answer.to_string().into_bytes(),
            })
        })
    });
    egress::stand_in_for_this_process(Egress::stand_in(resolve, send));
}

fn records() -> Vec<ActionDef> {
    vec![ActionDef {
        name: "records.list",
        permission: "records.read",
        kind: ActionKind::Read,
        confirm: false,
        script_safe: true,
        summary: "The records with these words",
        personal: &[],
        handler: |_, _| {
            Box::pin(async {
                Ok(serde_json::json!({
                    "items": [{ "id": "record:one", "name": "a record" }],
                    "next": null,
                }))
            })
        },
    }]
}

async fn ready() -> Result<Ctx> {
    configured();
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
    xlarge_platform::entitlement::grant(&db, "acme", "records", None, None).await?;
    let handle = db.tenant(&TenantId::parse("acme")?).await?;
    identity::migrate(&handle).await?;
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@example.com".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant = identity::sign_in(&handle, "owner@example.com", "a long enough password").await?;
    Ctx::open(
        &db,
        &xlarge_platform::files::Store::in_memory(),
        "acme",
        &grant.token,
    )
    .await
}

fn registry() -> Result<Registry> {
    let mut registry = Registry::new();
    registry.add(agents::definitions())?;
    registry.add(lending::definitions())?;
    registry.add(records())?;
    registry.lendable(
        "records",
        &[],
        &[LendsDecl {
            name: "records.all".into(),
            summary: "Read the records".into(),
            actions: vec!["records.list".into()],
            rate: 600,
            days: 30,
        }],
    )?;
    Ok(registry)
}

fn user_words(body: &serde_json::Value) -> Vec<String> {
    body["messages"]
        .as_array()
        .map(|messages| {
            messages
                .iter()
                .filter(|message| message["role"] == "user")
                .filter_map(|message| message["content"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn tool_names(body: &serde_json::Value) -> Vec<String> {
    body["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter_map(|tool| tool["function"]["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn what_the_model_was_sent_is_what_the_wire_carried() -> Result<()> {
    let ctx = ready().await?;
    let registry = registry()?;
    registry
        .call(
            &ctx,
            "agents.lend",
            serde_json::json!({ "rights": "records.all" }),
        )
        .await?;
    let provider = agents::provider_for_person(ctx.handle(), Some(ctx.actor())).await?;
    // turkish-on-purpose: the question is the Turkish one the demo asks.
    let answered: Answered = turn::ask(
        &registry,
        &ctx,
        provider.as_ref(),
        "stokta 5'ten az kalan ürünler",
        "records.all",
    )
    .await?;

    let wire = WIRE.lock().expect("the wire").clone();
    assert_eq!(wire.len(), 2, "one tool call, then the answer");
    let first: serde_json::Value = serde_json::from_slice(&wire[0].body).expect("JSON");
    let second: serde_json::Value = serde_json::from_slice(&wire[1].body).expect("JSON");

    let record = answered.sent_record.clone().expect("the record");
    assert_eq!(record.words, user_words(&first));
    assert_eq!(record.words, user_words(&second));
    assert_eq!(
        answered.sent.as_deref(),
        record.words.last().map(String::as_str)
    );
    // A provider's tool name may not hold a dot: our wire writes
    // `records.list` as `records__list` and reads it back (rig.rs). The record
    // keeps the action's own name, so compare through that one translation.
    let offered: Vec<String> = tool_names(&second)
        .into_iter()
        .map(|name| name.replacen("__", ".", 1))
        .collect();
    assert_eq!(record.tools, offered);

    let made = second["messages"]
        .as_array()
        .and_then(|messages| {
            messages
                .iter()
                .find(|message| message["role"] == "assistant")
        })
        .and_then(|message| message["tool_calls"].as_array())
        .and_then(|calls| calls.first())
        .expect("the tool call the model made");
    assert_eq!(record.calls.len(), 1);
    let call = &record.calls[0];
    assert_eq!(call.tool, made["function"]["name"]);
    let input: serde_json::Value =
        serde_json::from_str(made["function"]["arguments"].as_str().unwrap_or_default())
            .expect("the arguments");
    assert_eq!(call.input, input);

    let told = second["messages"]
        .as_array()
        .and_then(|messages| {
            messages
                .iter()
                .rev()
                .find(|message| message["role"] == "tool")
        })
        .and_then(|message| message["content"].as_str())
        .expect("the line the model was told");
    let told: serde_json::Value = serde_json::from_str(told).expect("the told JSON");
    assert_eq!(call.told, told);
    Ok(())
}
