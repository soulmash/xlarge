//! Test 1 of spec 148, part C: names, numbers and addresses become references
//! before a model sees the person's words.
//!
//! The 200 sentences are the fixture; the two asks at the end use a real run,
//! a real database and a scripted model, so they prove a name with two records
//! is a card with no byte on the wire and that the record the person chooses
//! is the id the tool is given.

use xlarge_platform::agents::guard::DisplayName;
use xlarge_platform::agents::provider::{Asked, Reply, Said, Scripted};
use xlarge_platform::agents::redact::{Rewrite, rewrite};
use xlarge_platform::agents::turn::{self, Outcome};
use xlarge_platform::agents::{self, CompanyModel, Settings};
use xlarge_platform::context::Ctx;
use xlarge_platform::db::{Db, TenantId};
use xlarge_platform::error::Result;
use xlarge_platform::files::Store;
use xlarge_platform::identity::{self, NewUser, Role};
use xlarge_platform::lending;
use xlarge_platform::manifest::LendsDecl;
use xlarge_platform::registry::{ActionDef, ActionKind, Registry};
use xlarge_platform::tenant::{self, NewTenant};

// turkish-on-purpose: the names, suffixes and words below are the thing this test measures.
/// The names the fixture is written against.
fn names() -> Vec<DisplayName> {
    vec![
        DisplayName::new("Ahmet Yılmaz", "partner", "partner:ahmet"),
        DisplayName::new("Ada Kafe", "partner", "partner:ada-kafe"),
        DisplayName::new("Kafe Ada", "partner", "partner:kafe-ada"),
        DisplayName::new("Deniz Yılmaz", "employee", "employee:deniz-yilmaz"),
        DisplayName::new("Mehmet Kaya", "employee", "employee:mehmet"),
        DisplayName::new("Acme Ltd", "partner", "partner:acme"),
        DisplayName::new("Ay", "contact", "contact:ay"),
        DisplayName::new("Deniz", "contact", "contact:deniz"),
        DisplayName::new("Ada", "contact", "contact:ada"),
    ]
}

const FIXTURE: &str = include_str!("fixtures/redact-200.tsv");

/// **Two hundred Turkish sentences, and exactly what the model may see.** A
/// suffix disappears with its name, case and Turkish letters do not matter,
/// two names are two references, and a common word is a name only when the
/// sentence makes it one. Every pattern has its valid and invalid shape, and
/// dates and amounts stay.
#[test]
fn two_hundred_sentences_become_references_and_nothing_else() {
    let mut seen = 0;
    for (number, line) in FIXTURE.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (input, expected) = line
            .split_once('\t')
            .unwrap_or_else(|| panic!("line {} has no expected output: {line}", number + 1));
        // A sentence may hold a line break; the fixture writes it as `\n`.
        let input = input.replace("\\n", "\n");
        let mut references = turn::References::for_a_run();
        match rewrite(&names(), &input, &[], &mut references) {
            Rewrite::Words(words) => assert_eq!(words, expected, "line {}: {input:?}", number + 1),
            Rewrite::Choose(candidates) => {
                panic!("line {}: unexpected choice {candidates:?}", number + 1)
            }
        }
        seen += 1;
    }
    assert_eq!(seen, 200, "the fixture holds 200 sentences");
}

/// A sample code is a display name, so it is `@n` even though it is also a
/// long number. A number that is not a name stays `@p` (spec 150).
// turkish-on-purpose: the sentence is the Turkish ask spec 150 names, and the redacted words are what is measured.
#[test]
fn a_sample_code_is_a_name_and_a_plain_number_stays_a_pattern() {
    let mut named = names();
    named.push(DisplayName::new("24-118", "sample", "sample:24118"));
    let mut references = turn::References::for_a_run();
    match rewrite(
        &named,
        "24-118 numunesinin sonuçlarını aç",
        &[],
        &mut references,
    ) {
        Rewrite::Words(words) => assert_eq!(words, "@n1 numunesinin sonuçlarını aç"),
        Rewrite::Choose(candidates) => panic!("unexpected choice {candidates:?}"),
    }
    let mut references = turn::References::for_a_run();
    match rewrite(&names(), "hesap 123456", &[], &mut references) {
        Rewrite::Words(words) => assert_eq!(words, "hesap @p1"),
        Rewrite::Choose(candidates) => panic!("unexpected choice {candidates:?}"),
    }
}

/// The same matching twice: a name inside a longer name, and a common word
/// bound by a suffix, are not two references.
// turkish-on-purpose: the sentences below are Turkish names with suffixes.
#[test]
fn a_longer_name_and_a_suffix_are_one_match() {
    for (input, expected) in [
        ("Deniz Yılmaz'a not", "@n1 not"),
        ("Ada Kafe'ye teklif", "@n1 teklif"),
        ("Ay'a not", "@n1 not"),
        ("bu ay raporu", "bu ay raporu"),
    ] {
        let mut references = turn::References::for_a_run();
        let Rewrite::Words(words) = rewrite(&names(), input, &[], &mut references) else {
            panic!("{input}: unexpected choice");
        };
        assert_eq!(words, expected, "{input}");
    }
}

fn configured() {
    agents::configure(Settings {
        sealing: None,
        cloud_closed: false,
        local: Vec::new(),
        company: Some(CompanyModel {
            url: "https://company.example/v1".into(),
            key: "sk-redact-test".into(),
            models: vec!["scripted".into()],
            max_tokens: 4000,
            max_input_tokens: 32000,
            budget: std::time::Duration::from_secs(5),
            asks_hour_person: 1000,
            asks_day_person: 10_000,
            asks_day_workspace: 10_000,
        }),
    });
}

fn read() -> Vec<ActionDef> {
    vec![ActionDef {
        name: "redact.get",
        permission: "redact.read",
        kind: ActionKind::Read,
        confirm: false,
        script_safe: true,
        summary: "One partner the person named",
        personal: &[],
        handler: |_ctx, input| {
            Box::pin(async move {
                Ok(serde_json::json!({
                    "id": input["id"],
                    "name": "the record",
                }))
            })
        },
    }]
}

struct Ready {
    ctx: Ctx,
    registry: Registry,
}

async fn ready() -> Result<Ready> {
    configured();
    let db = Db::in_memory().await?;
    tenant::create(
        &db,
        NewTenant {
            key: "redact".into(),
            name: "Redact".into(),
            timezone: None,
            base_currency: None,
            state: None,
        },
    )
    .await?;
    xlarge_platform::entitlement::grant(&db, "redact", "redact", None, None).await?;
    let handle = db.tenant(&TenantId::parse("redact")?).await?;
    identity::migrate(&handle).await?;
    // Two records with one display name: the card is the only way forward.
    for _ in 0..2 {
        handle
            .conn()
            .query("CREATE redact_partner SET name = 'Ada Kafe';")
            .await
            .map_err(xlarge_platform::error::AppError::from)?
            .check()
            .map_err(xlarge_platform::error::AppError::from)?;
    }
    identity::create_user(
        &handle,
        NewUser {
            email: "owner@redact.example".into(),
            name: "Owner".into(),
            role: Role::Owner,
            password: Some("a long enough password".into()),
        },
    )
    .await?;
    let grant =
        identity::sign_in(&handle, "owner@redact.example", "a long enough password").await?;
    let ctx = Ctx::open(&db, &Store::in_memory(), "redact", &grant.token).await?;
    let mut registry = Registry::new();
    registry.add(agents::definitions())?;
    registry.add(lending::definitions())?;
    registry.add(read())?;
    registry.lendable(
        "redact",
        &[],
        &[LendsDecl {
            name: "redact.all".into(),
            summary: "Read the partner the person named".into(),
            actions: vec!["redact.get".into()],
            rate: 60,
            days: 30,
        }],
    )?;
    registry
        .call(
            &ctx,
            "agents.lend",
            serde_json::json!({ "rights": "redact.all" }),
        )
        .await?;
    Ok(Ready { ctx, registry })
}

/// The person's words as the model was last sent them.
fn last_person(asked: &Asked) -> String {
    asked
        .said
        .iter()
        .rev()
        .find_map(|said| match said {
            Said::Person { words } => Some(words.clone()),
            _ => None,
        })
        .expect("the person's words")
}

/// **Two partners named alike are a card, not a model call.** The person picks
/// one, and the tool is given that record's id; the model sees only `@n1`.
#[tokio::test]
async fn two_partners_with_one_name_are_a_card_and_the_chosen_record_reaches_the_tool() -> Result<()>
{
    let ready = ready().await?;
    let provider = Scripted::answering(vec![
        Box::new(|asked: &Asked| {
            let words = last_person(asked);
            let reference = words
                .split_whitespace()
                .find(|word| word.starts_with("@n"))
                .expect("a name reference")
                .to_string();
            Reply::calling("redact.get", serde_json::json!({ "id": reference }))
        }),
        Box::new(|_: &Asked| Reply::saying("done")),
    ]);
    let card = turn::ask(
        &ready.registry,
        &ready.ctx,
        &provider,
        "Ada Kafe'ye not yaz",
        "redact.all",
    )
    .await?;
    assert!(provider.sent().is_empty(), "no byte reached the wire");
    let Outcome::Choosing { candidates } = &card.steps[0].outcome else {
        panic!("not a choice: {:?}", card.steps);
    };
    assert_eq!(candidates.len(), 2);
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.name == "Ada Kafe")
    );
    assert!(
        candidates
            .iter()
            .all(|candidate| candidate.kind == "redact_partner")
    );
    let chosen = candidates[0].id.clone();

    let answered = turn::ask_choosing(
        &ready.registry,
        &ready.ctx,
        &provider,
        "Ada Kafe'ye not yaz",
        "redact.all",
        vec![chosen.clone()],
    )
    .await?;
    assert_eq!(answered.words.as_deref(), Some("done"));
    assert_eq!(answered.sent.as_deref(), Some("@n1 not yaz"));
    let Outcome::Done { answer } = &answered.steps[0].outcome else {
        panic!("not done: {:?}", answered.steps);
    };
    assert_eq!(answer["id"], chosen, "the tool was given the chosen record");
    let sent = provider.sent();
    assert!(!sent.is_empty());
    assert!(
        sent.iter().all(|call| !call.contains("Ada Kafe")),
        "the model saw the candidates"
    );
    assert!(sent.iter().any(|call| call.contains("@n1")));
    Ok(())
}

/// A value pattern is a reference too, and the tool is given the value the
/// person wrote while the model saw only `@p1`.
#[tokio::test]
async fn a_pattern_is_a_value_reference_and_the_tool_gets_the_value() -> Result<()> {
    let ready = ready().await?;
    let provider = Scripted::answering(vec![
        Box::new(|_: &Asked| Reply::calling("redact.get", serde_json::json!({ "id": "@p1" }))),
        Box::new(|_: &Asked| Reply::saying("done")),
    ]);
    let answered = turn::ask(
        &ready.registry,
        &ready.ctx,
        &provider,
        "mail ada@example.com",
        "redact.all",
    )
    .await?;
    let Outcome::Done { answer } = &answered.steps[0].outcome else {
        panic!("not done: {:?}", answered.steps);
    };
    assert_eq!(answer["id"], "ada@example.com");
    assert_eq!(answered.sent.as_deref(), Some("mail @p1"));
    let sent = provider.sent();
    assert!(sent.iter().all(|call| !call.contains("ada@example.com")));
    assert!(sent.iter().any(|call| call.contains("@p1")));
    Ok(())
}
