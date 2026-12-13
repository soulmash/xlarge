//! `screen.open` on the turn (spec 150, A and B).
//! A staff ask for the subscription screen is refused. An invoice list is
//! told opened. A URL or a bare name is refused. A canary that lives only in
//! the rows is not on the wire. An open about a customer draws that
//! customer's invoices. The menu's list, and a posted partner id with no
//! open, stay unfiltered. The laboratory's sentences are walked where the
//! laboratory is (spec 207 step 2.4).
#![cfg(test)]

use xlarge_platform::agents::provider::{Asked, Line, Reply, Scripted};
use xlarge_platform::agents::turn::{self, Outcome};
use xlarge_platform::context::Ctx;
use xlarge_platform::identity::Role;

use crate::walk_helpers::{Fixture, ready};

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

fn opens(input: serde_json::Value) -> Vec<Line> {
    vec![
        Box::new(move |_: &Asked| Reply::calling("screen.open", input.clone())),
        Box::new(|_: &Asked| Reply::saying("Done.")),
    ]
}

fn wire(provider: &Scripted) -> String {
    provider.sent().join("\n")
}

fn told_lines(provider: &Scripted) -> Vec<serde_json::Value> {
    let mut told = Vec::new();
    for text in provider.sent() {
        let asked: serde_json::Value = serde_json::from_str(&text).expect("the ask is JSON");
        for said in asked["said"].as_array().into_iter().flatten() {
            if said["from"] == "tool" {
                told.push(said["told"].clone());
            }
        }
    }
    told
}

fn surface_enum(provider: &Scripted) -> Vec<String> {
    let asked: serde_json::Value =
        serde_json::from_str(&provider.sent()[0]).expect("the first ask is JSON");
    let tool = asked["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .find(|tool| tool["name"] == "screen.open")
        .expect("screen.open is offered");
    tool["input"]["properties"]["screens"]["items"]["properties"]["surface"]["enum"]
        .as_array()
        .expect("the schema lists the screens")
        .iter()
        .filter_map(|id| id.as_str().map(str::to_string))
        .collect()
}

/// Staff cannot open the subscription screen, and nothing from its rows is
/// told. A person who may open invoices, and one customer's, is told they
/// opened. A URL or a bare name is refused, and is not repeated. A canary
/// that lives only in the rows never reaches the wire.
#[tokio::test]
async fn a_screen_opens_from_the_turn_or_is_refused() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "agents.set_model",
        serde_json::json!({ "place": "local", "endpoint": "in-the-building", "model": "qwen" }),
    )
    .await;
    let staff = fixture.joins_as("staff@example.com", Role::Staff).await;
    for token in [&owner, &staff] {
        call(
            &fixture,
            token,
            "agents.lend",
            serde_json::json!({ "rights": "agents.reading" }),
        )
        .await;
    }

    let partner = call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Zephyrine Quillworth", "kind": "customer" }),
    )
    .await;
    let partner_id = partner["id"].as_str().expect("a partner").to_string();
    call(
        &fixture,
        &owner,
        "invoice.create",
        serde_json::json!({
            "partner": partner_id,
            "note": "CANARYROW9F3C"
        }),
    )
    .await;

    let subscription = call(
        &fixture,
        &owner,
        "workspace.subscription",
        serde_json::json!({}),
    )
    .await;

    let registry = crate::modules::registry().expect("a registry");
    let staff_ctx = Ctx::open(&fixture.db, &fixture.files, "acme", &staff)
        .await
        .expect("the staff session");
    let owner_ctx = Ctx::open(&fixture.db, &fixture.files, "acme", &owner)
        .await
        .expect("the owner's session");

    let staff_provider = Scripted::answering(opens(serde_json::json!({
        "screens": [{ "surface": "workspace.subscription" }]
    })));
    let staff_ask = turn::ask(
        &registry,
        &staff_ctx,
        &staff_provider,
        "open the subscription",
        "agents.reading",
    )
    .await
    .expect("staff asked");
    assert!(matches!(
        staff_ask.steps[0].outcome,
        Outcome::Refused { .. }
    ));
    let screens = surface_enum(&staff_provider);
    assert!(
        !screens.iter().any(|id| id == "workspace.subscription"),
        "staff schema advertises the subscription screen: {screens:?}"
    );
    assert!(
        screens.iter().any(|id| id == "invoice.invoices"),
        "staff schema dropped the invoice list"
    );
    let staff_told = told_lines(&staff_provider);
    assert_eq!(
        staff_told,
        vec![
            serde_json::json!({ "refused": "screen.refused", "surface": "workspace.subscription" })
        ]
    );
    let staff_wire = wire(&staff_provider);
    if let Some(lines) = subscription.get("lines").and_then(|lines| lines.as_array()) {
        for line in lines {
            if let Some(price) = line.get("price").and_then(|price| price.as_str()) {
                assert!(
                    !staff_wire.contains(price),
                    "a subscription price reached the wire: {price}"
                );
            }
        }
    }
    assert!(!staff_wire.contains("CANARYROW9F3C"));
    assert!(!staff_wire.contains("Zephyrine"));

    let invoices = Scripted::answering(opens(serde_json::json!({
        "screens": [{ "surface": "invoice.invoices" }]
    })));
    let opened = turn::ask(
        &registry,
        &owner_ctx,
        &invoices,
        "open the invoices",
        "agents.reading",
    )
    .await
    .expect("the list opened");
    assert_eq!(
        told_lines(&invoices),
        vec![serde_json::json!({ "opened": ["invoice.invoices"] })]
    );
    assert!(matches!(opened.steps[0].outcome, Outcome::Done { .. }));
    let invoice_wire = wire(&invoices);
    assert!(!invoice_wire.contains("Zephyrine"), "{invoice_wire}");
    assert!(!invoice_wire.contains("CANARYROW9F3C"), "{invoice_wire}");
    assert!(!invoice_wire.contains(&partner_id), "{invoice_wire}");

    let about = Scripted::answering(opens(serde_json::json!({
        "screens": [{ "surface": "invoice.invoices", "about": "@n1" }]
    })));
    let named = turn::ask(
        &registry,
        &owner_ctx,
        &about,
        // turkish-on-purpose: the ask is the Turkish sentence spec 150 names, and the name must leave the wire as @n1.
        "Zephyrine Quillworth'un faturalarını aç",
        "agents.reading",
    )
    .await
    .expect("the customer's invoices opened");
    assert_eq!(
        told_lines(&about),
        vec![serde_json::json!({ "opened": ["invoice.invoices"], "about": "@n1" })]
    );
    let open = named.steps[0]
        .open
        .as_ref()
        .expect("the person is shown the open");
    assert_eq!(open.screen, "screen:invoice.invoices");
    assert!(
        open.context
            .get("open")
            .and_then(|token| token.as_str())
            .is_some()
    );
    assert!(open.context.get("partner").is_none());
    assert_eq!(open.name.as_deref(), Some("Zephyrine Quillworth"));
    let about_wire = wire(&about);
    assert!(!about_wire.contains("Zephyrine"), "{about_wire}");
    assert!(!about_wire.contains(&partner_id), "{about_wire}");
    assert!(about_wire.contains("@n1"));

    let url = "https://evil.example/steal";
    let bad_url = Scripted::answering(opens(serde_json::json!({
        "screens": [{ "surface": url }]
    })));
    turn::ask(
        &registry,
        &owner_ctx,
        &bad_url,
        "open this",
        "agents.reading",
    )
    .await
    .expect("the url was refused");
    let url_told = told_lines(&bad_url);
    assert_eq!(
        url_told,
        vec![serde_json::json!({ "refused": "screen.refused" })]
    );
    assert!(!url_told[0].to_string().contains("evil.example"));

    let bare = Scripted::answering(opens(serde_json::json!({
        // turkish-on-purpose: a bare Turkish name is not a surface id, and the refusal must not echo it.
        "screens": [{ "surface": "Ahmet Yılmaz" }]
    })));
    turn::ask(&registry, &owner_ctx, &bare, "open this", "agents.reading")
        .await
        .expect("the name was refused");
    let bare_told = told_lines(&bare);
    assert_eq!(
        bare_told,
        vec![serde_json::json!({ "refused": "screen.refused" })]
    );
    assert!(!bare_told[0].to_string().contains("Ahmet"));
}

fn model_of(screen: &serde_json::Value) -> serde_json::Value {
    let messages = if let Some(messages) = screen.as_array() {
        messages.clone()
    } else {
        screen
            .get("messages")
            .and_then(|messages| messages.as_array())
            .cloned()
            .unwrap_or_default()
    };
    messages
        .into_iter()
        .find_map(|message| message.get("updateDataModel")?.get("value").cloned())
        .unwrap_or_else(|| panic!("the screen has no data model: {screen}"))
}

fn customer_names(rows: &serde_json::Value) -> Vec<String> {
    let Some(rows) = rows.as_array() else {
        return Vec::new();
    };
    let mut names: Vec<String> = rows
        .iter()
        .filter_map(|row| row.get("customerName").and_then(|name| name.as_str()))
        .map(str::to_string)
        .collect();
    names.sort();
    names
}

/// The sentence spec 150 names draws that customer's invoices. The menu's
/// invoice list, and a posted partner id with no open, draw both.
#[tokio::test]
async fn an_open_filters_the_list_to_one_customer() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "agents.set_model",
        serde_json::json!({ "place": "local", "endpoint": "in-the-building", "model": "qwen" }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "agents.lend",
        serde_json::json!({ "rights": "agents.reading" }),
    )
    .await;

    let ahmet = "Ahmet Bey";
    let other = "Brass Lantern";
    let ahmet_id = call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": ahmet, "kind": "customer" }),
    )
    .await["id"]
        .as_str()
        .expect("Ahmet")
        .to_string();
    let other_id = call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": other, "kind": "customer" }),
    )
    .await["id"]
        .as_str()
        .expect("the other customer")
        .to_string();
    for partner in [&ahmet_id, &other_id] {
        call(
            &fixture,
            &owner,
            "invoice.create",
            serde_json::json!({ "partner": partner }),
        )
        .await;
    }

    let registry = crate::modules::registry().expect("a registry");
    let owner_ctx = Ctx::open(&fixture.db, &fixture.files, "acme", &owner)
        .await
        .expect("the owner's session");
    let about = Scripted::answering(opens(serde_json::json!({
        "screens": [{ "surface": "invoice.invoices", "about": "@n1" }]
    })));
    let named = turn::ask(
        &registry,
        &owner_ctx,
        &about,
        // turkish-on-purpose: the ask is the sentence spec 150 names, and the name must leave the wire as @n1.
        "Ahmet Bey'in faturalarını aç",
        "agents.reading",
    )
    .await
    .expect("the customer's invoices opened");
    assert_eq!(
        told_lines(&about),
        vec![serde_json::json!({ "opened": ["invoice.invoices"], "about": "@n1" })]
    );
    let told = wire(&about);
    assert!(!told.contains(ahmet), "{told}");
    assert!(!told.contains(&ahmet_id), "{told}");
    let open = named.steps[0]
        .open
        .as_ref()
        .expect("the person is shown the open");
    assert_eq!(open.screen, "screen:invoice.invoices");
    assert_eq!(open.name.as_deref(), Some(ahmet));
    let token = open.context["open"].as_str().expect("an open token");

    let filtered = call(
        &fixture,
        &owner,
        "screen:invoice.invoices",
        serde_json::json!({ "open": token }),
    )
    .await;
    let filtered_text = filtered.to_string();
    let model = model_of(&filtered);
    let invoices = &model["invoices"];
    assert_eq!(customer_names(invoices), vec![ahmet.to_string()]);
    assert!(
        !invoices.to_string().contains(&ahmet_id),
        "the partner id was copied onto a row: {invoices}"
    );
    assert!(
        !filtered_text.contains("searchText"),
        "the search box was filled: {filtered_text}"
    );
    assert!(
        filtered_text.contains(token),
        "the open token did not stay with the list"
    );
    assert!(
        !filtered_text.contains(&format!("\"partner\":\"{ahmet_id}\"")),
        "the partner id was written into the query: {filtered_text}"
    );

    let menu = call(
        &fixture,
        &owner,
        "screen:invoice.invoices",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(
        customer_names(&model_of(&menu)["invoices"]),
        vec![ahmet.to_string(), other.to_string()]
    );

    let posted = call(
        &fixture,
        &owner,
        "screen:invoice.invoices",
        serde_json::json!({ "partner": ahmet_id }),
    )
    .await;
    assert_eq!(
        customer_names(&model_of(&posted)["invoices"]),
        vec![ahmet.to_string(), other.to_string()],
        "a partner id posted with the screen filtered it"
    );
    let action = call(
        &fixture,
        &owner,
        "invoice.invoices",
        serde_json::json!({ "partner": ahmet_id }),
    )
    .await;
    assert_eq!(
        customer_names(&action["rows"]),
        vec![ahmet.to_string(), other.to_string()],
        "a posted partner id with no open filtered the list"
    );
}

async fn counted(fixture: &Fixture, table: &str) -> u64 {
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let rows: Vec<serde_json::Value> = handle
        .conn()
        .query(format!("SELECT count() AS n FROM {table} GROUP ALL"))
        .await
        .expect("a count")
        .take(0)
        .expect("a count");
    rows.first().and_then(|row| row["n"].as_u64()).unwrap_or(0)
}

fn did(answered: &xlarge_platform::agents::turn::Answered, action: &str) -> bool {
    answered.steps.iter().any(|step| step.action == action)
}

/// The appointment sentence resolves the customer and the start, and does
/// not book. A phone in the note, a note the person did not type, and staff
/// each refuse the whole draft. Nothing is written.
#[tokio::test]
async fn a_filled_open_resolves_a_draft_or_refuses_it() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "agents.set_model",
        serde_json::json!({ "place": "local", "endpoint": "in-the-building", "model": "qwen" }),
    )
    .await;
    let staff = fixture.joins_as("staff@example.com", Role::Staff).await;
    for token in [&owner, &staff] {
        call(
            &fixture,
            token,
            "agents.lend",
            serde_json::json!({ "rights": "agents.reading" }),
        )
        .await;
    }
    let partner = call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Brindle Quillworth", "kind": "customer" }),
    )
    .await;
    let partner_id = partner["id"].as_str().expect("a partner").to_string();
    let before = counted(&fixture, "appointment").await;

    let registry = crate::modules::registry().expect("a registry");
    let owner_ctx = Ctx::open(&fixture.db, &fixture.files, "acme", &owner)
        .await
        .expect("the owner's session");
    let staff_ctx = Ctx::open(&fixture.db, &fixture.files, "acme", &staff)
        .await
        .expect("the staff session");
    let tomorrow = owner_ctx
        .today()
        .date
        .checked_add_signed(chrono::Duration::days(1))
        .expect("a tomorrow");
    let starts = format!("{tomorrow}T10:00");
    let later = format!("{tomorrow}T11:00");
    // turkish-on-purpose: the ask is the appointment sentence, and the name must leave the wire as @n1.
    let sentence = "Yarın 10'a Brindle Quillworth randevu";

    // turkish-on-purpose: the draft repeats the day word the person typed.
    let booked = Scripted::answering(opens(serde_json::json!({
        "screens": [{
            "surface": "appointment.list",
            "draft": { "partner": "@n1", "startsAt": "yarın 10" }
        }]
    })));
    let opened = turn::ask(&registry, &owner_ctx, &booked, sentence, "agents.reading")
        .await
        .expect("the draft resolved");
    assert!(
        booked.sent()[0].contains("\"draft\""),
        "the tool does not offer a draft"
    );
    assert_eq!(
        told_lines(&booked),
        vec![serde_json::json!({ "opened": ["appointment.list"] })]
    );
    assert!(!did(&opened, "appointment.create"));
    let open = opened.steps[0]
        .open
        .as_ref()
        .expect("the person is shown the dialog");
    assert_eq!(open.screen, "screen:appointment.list");
    assert_eq!(open.dialog.as_deref(), Some("create"));
    assert_eq!(open.context, serde_json::json!({}));
    assert_eq!(open.name.as_deref(), Some("Brindle Quillworth"));
    let draft = open.draft.as_ref().expect("a draft");
    assert_eq!(
        draft.get("partner").map(String::as_str),
        Some(partner_id.as_str())
    );
    assert_eq!(
        draft.get("startsAt").map(String::as_str),
        Some(starts.as_str())
    );
    assert_eq!(
        open.draft_names
            .as_ref()
            .and_then(|names| names.get("partner"))
            .map(String::as_str),
        Some("Brindle Quillworth")
    );
    let booked_wire = wire(&booked);
    assert!(!booked_wire.contains("Brindle"), "{booked_wire}");
    assert!(!booked_wire.contains(&partner_id), "{booked_wire}");
    assert!(booked_wire.contains("@n1"));
    assert!(!booked_wire.contains(&starts), "{booked_wire}");

    let stamped = Scripted::answering(opens(serde_json::json!({
        "screens": [{
            "surface": "appointment.list",
            "draft": { "partner": "@n1", "startsAt": starts }
        }]
    })));
    let same = turn::ask(&registry, &owner_ctx, &stamped, sentence, "agents.reading")
        .await
        .expect("the matching timestamp resolved");
    let same_open = same.steps[0].open.as_ref().expect("the dialog");
    assert_eq!(
        same_open
            .draft
            .as_ref()
            .and_then(|draft| draft.get("startsAt"))
            .map(String::as_str),
        Some(starts.as_str())
    );
    assert!(!did(&same, "appointment.create"));

    let shifted = Scripted::answering(opens(serde_json::json!({
        "screens": [{
            "surface": "appointment.list",
            "draft": { "partner": "@n1", "startsAt": later }
        }]
    })));
    let wrong = turn::ask(&registry, &owner_ctx, &shifted, sentence, "agents.reading")
        .await
        .expect("the other hour was refused");
    assert!(
        wrong.steps[0].open.is_none(),
        "a mismatched draft was shown"
    );
    assert!(matches!(wrong.steps[0].outcome, Outcome::Refused { .. }));
    assert!(!did(&wrong, "appointment.create"));
    assert!(
        !told_lines(&shifted)
            .iter()
            .any(|line| line.to_string().contains(&later))
    );

    let phone = "+90 555 111 22 33";
    // turkish-on-purpose: the draft repeats the day word the person typed, and the phone is invented.
    let with_phone = Scripted::answering(opens(serde_json::json!({
        "screens": [{
            "surface": "appointment.list",
            "draft": { "partner": "@n1", "startsAt": "yarın 10", "note": phone }
        }]
    })));
    let refused_phone = turn::ask(
        &registry,
        &owner_ctx,
        &with_phone,
        sentence,
        "agents.reading",
    )
    .await
    .expect("the phone was refused");
    assert!(refused_phone.steps[0].open.is_none());
    assert!(!did(&refused_phone, "appointment.create"));
    let phone_told = told_lines(&with_phone);
    assert!(
        phone_told
            .iter()
            .all(|line| !line.to_string().contains("555")),
        "the phone was handed back: {phone_told:?}"
    );

    // turkish-on-purpose: the draft repeats the day word the person typed, and the note is not in the ask.
    let invented = Scripted::answering(opens(serde_json::json!({
        "screens": [{
            "surface": "appointment.list",
            "draft": { "partner": "@n1", "startsAt": "yarın 10", "note": "bring the folder" }
        }]
    })));
    let refused_note = turn::ask(&registry, &owner_ctx, &invented, sentence, "agents.reading")
        .await
        .expect("the invented note was refused");
    assert!(refused_note.steps[0].open.is_none());
    assert!(!did(&refused_note, "appointment.create"));

    // turkish-on-purpose: the draft repeats the day word the person typed.
    let staff_provider = Scripted::answering(opens(serde_json::json!({
        "screens": [{
            "surface": "appointment.list",
            "draft": { "partner": "@n1", "startsAt": "yarın 10" }
        }]
    })));
    let staff_ask = turn::ask(
        &registry,
        &staff_ctx,
        &staff_provider,
        sentence,
        "agents.reading",
    )
    .await
    .expect("staff were refused");
    assert!(
        surface_enum(&staff_provider)
            .iter()
            .any(|id| id == "appointment.list"),
        "staff may not open the list, so this did not test the form"
    );
    assert!(
        staff_ask.steps[0].open.is_none(),
        "staff were shown the dialog"
    );
    assert!(matches!(
        staff_ask.steps[0].outcome,
        Outcome::Refused { .. }
    ));
    assert!(!did(&staff_ask, "appointment.create"));

    assert_eq!(counted(&fixture, "appointment").await, before);
}
