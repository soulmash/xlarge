//! Own scripts through the doors (spec 135 and 136).
#![cfg(test)]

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

async fn refused(
    fixture: &Fixture,
    token: &str,
    action: &str,
    context: serde_json::Value,
) -> String {
    let (status, answer) = fixture
        .post(
            serde_json::json!({ "surfaceId": "", "action": action, "context": context }),
            Some(token),
        )
        .await;
    let code = answer["code"]
        .as_str()
        .or(answer["error"]["code"].as_str())
        .unwrap_or("");
    format!("{code}/{status}")
}

/// An approved script reads a product and writes a note; a third action is
/// refused. A draft does not run; a changed approved script keeps the old
/// text until the new one is approved. Someone who is not the owner cannot
/// approve.
#[tokio::test]
async fn an_approved_script_reads_a_product_and_a_draft_does_not_run() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let product = call(
        &fixture,
        &owner,
        "products.create",
        serde_json::json!({ "sku": "SCR-1", "name": "Scripted", "unit": "KG" }),
    )
    .await;
    let product_id = product["id"].as_str().expect("an id");

    let made = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Note on a product",
            "text": r#"let p = call("products.get", #{ id: input.id }); call("talk.write", #{ kind: "product", id: input.id, screen: "products.product", text: "seen " + p.name }); p"#,
            "grants": "products.get, talk.write",
        }),
    )
    .await;
    let id = made["id"].as_str().expect("a script").to_string();

    let draft_code = refused(
        &fixture,
        &owner,
        "scripts.run",
        serde_json::json!({ "id": id, "input": { "id": product_id } }),
    )
    .await;
    assert!(draft_code.contains("scripts.not_approved"), "{draft_code}");

    call(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": id, "digest": made["digest"] }),
    )
    .await;

    let ran = call(
        &fixture,
        &owner,
        "scripts.run",
        serde_json::json!({ "id": id, "input": { "id": product_id } }),
    )
    .await;
    assert_eq!(ran["ended"], "ok", "{ran}");
    assert_eq!(ran["answer"]["name"], "Scripted", "{ran}");

    let talk = call(
        &fixture,
        &owner,
        "talk.on",
        serde_json::json!({ "kind": "product", "id": product_id }),
    )
    .await;
    let text = format!("{talk}");
    assert!(text.contains("seen Scripted"), "{talk}");

    let denied = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Too much",
            "text": r#"call("partners.create", #{ name: "no" })"#,
            "grants": "products.get",
        }),
    )
    .await;
    let bad = denied["id"].as_str().expect("id").to_string();
    call(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": bad, "digest": denied["digest"] }),
    )
    .await;
    let refused_run = call(
        &fixture,
        &owner,
        "scripts.run",
        serde_json::json!({ "id": bad, "input": {} }),
    )
    .await;
    assert_eq!(refused_run["ended"], "refused", "{refused_run}");

    let manager = fixture.joins(Role::Manager).await;
    let other = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Manager cannot",
            "text": "1 + 1",
            "grants": "",
        }),
    )
    .await;
    let other_id = other["id"].as_str().expect("id").to_string();
    let code = refused(
        &fixture,
        &manager,
        "scripts.approve",
        serde_json::json!({ "id": other_id, "digest": other["digest"] }),
    )
    .await;
    assert!(
        code.contains("scripts.not_the_owner") || code.contains("action.not_allowed"),
        "{code}"
    );

    call(
        &fixture,
        &owner,
        "scripts.edit",
        serde_json::json!({
            "id": id,
            "text": "2 + 2",
            "version": 1,
        }),
    )
    .await;
    let still = call(
        &fixture,
        &owner,
        "scripts.run",
        serde_json::json!({ "id": id, "input": { "id": product_id } }),
    )
    .await;
    assert_eq!(still["answer"]["name"], "Scripted", "{still}");
}

/// An approved script subscribed to stock.received writes a note once,
/// however often the outbox is drained. A script that writes what it
/// listens to stops at depth three.
#[tokio::test]
async fn a_subscription_runs_once_per_event_and_stops_at_depth() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let product = call(
        &fixture,
        &owner,
        "products.create",
        serde_json::json!({ "sku": "SCR-2", "name": "Received", "unit": "KG" }),
    )
    .await;
    let product_id = product["id"].as_str().expect("an id").to_string();

    let made = call(
        &fixture,
        &owner,
        "scripts.propose",
        serde_json::json!({
            "name": "On receipt",
            "text": r#"call("talk.write", #{ kind: "product", id: input.product, screen: "products.product", text: "got it" })"#,
            "grants": "talk.write",
        }),
    )
    .await;
    let id = made["id"].as_str().expect("id").to_string();
    let before_code = refused(
        &fixture,
        &owner,
        "scripts.run",
        serde_json::json!({ "id": id }),
    )
    .await;
    assert!(
        before_code.contains("scripts.not_approved"),
        "{before_code}"
    );

    call(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": id, "digest": made["digest"] }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "scripts.subscribe",
        serde_json::json!({ "id": id, "event": "stock.received" }),
    )
    .await;

    let handle = fixture.db.tenant(&fixture.tenant).await.expect("handle");
    xlarge_platform::event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "product": product_id }),
    )
    .await
    .expect("an event");
    call(&fixture, &owner, "events.drain", serde_json::json!({})).await;
    call(&fixture, &owner, "events.drain", serde_json::json!({})).await;

    let talk = call(
        &fixture,
        &owner,
        "talk.on",
        serde_json::json!({ "kind": "product", "id": product_id }),
    )
    .await;
    let body = format!("{talk}");
    let times = body.matches("got it").count();
    assert_eq!(times, 1, "{talk}");
}

/// A script subscribed to stock.received that itself receives stock stops
/// at depth three: three runs that finish, then one row that records the
/// refusal. A further drain does not add another.
#[tokio::test]
async fn a_script_that_writes_what_it_listens_to_stops_at_depth() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    call(
        &fixture,
        &owner,
        "products.create",
        serde_json::json!({ "sku": "SCR-3", "name": "Looped", "unit": "KG" }),
    )
    .await;

    let made = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Receive again",
            "text": r#"call("stock.receive", #{ sku: "SCR-3", from: "SUPPLIER", to: "STOCK", qty: "1" })"#,
            "grants": "stock.receive",
        }),
    )
    .await;
    let id = made["id"].as_str().expect("id").to_string();
    call(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": id, "digest": made["digest"] }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "scripts.subscribe",
        serde_json::json!({ "id": id, "event": "stock.received" }),
    )
    .await;

    let handle = fixture.db.tenant(&fixture.tenant).await.expect("handle");
    xlarge_platform::event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "sku": "SCR-3" }),
    )
    .await
    .expect("an event");
    for _ in 0..6 {
        call(&fixture, &owner, "events.drain", serde_json::json!({})).await;
    }

    let shown = call(
        &fixture,
        &owner,
        "scripts.script",
        serde_json::json!({ "id": id }),
    )
    .await;
    let runs = shown["runs"].as_array().expect("runs");
    let ok = runs.iter().filter(|run| run["ended"] == "ok").count();
    let depth = runs.iter().filter(|run| run["ended"] == "depth").count();
    assert_eq!(ok, 3, "{shown}");
    assert_eq!(depth, 1, "{shown}");
}

/// A claim written before the drain is the run. The script's note is not
/// written again, even though no `script_run` row exists yet.
#[tokio::test]
async fn a_claim_on_an_event_is_not_run_again() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let product = call(
        &fixture,
        &owner,
        "products.create",
        serde_json::json!({ "sku": "SCR-CLAIM", "name": "Claimed", "unit": "KG" }),
    )
    .await;
    let product_id = product["id"].as_str().expect("an id").to_string();
    let made = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Note unless claimed",
            "text": r#"call("talk.write", #{ kind: "product", id: input.product, screen: "products.product", text: "from the claim" })"#,
            "grants": "talk.write",
        }),
    )
    .await;
    let id = made["id"].as_str().expect("id").to_string();
    call(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": id, "digest": made["digest"] }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "scripts.subscribe",
        serde_json::json!({ "id": id, "event": "stock.received" }),
    )
    .await;

    let handle = fixture.db.tenant(&fixture.tenant).await.expect("handle");
    let event_id = xlarge_platform::event::publish(
        &handle,
        "stock.received",
        serde_json::json!({ "product": product_id }),
    )
    .await
    .expect("an event");
    handle
        .conn()
        .query("CREATE type::record('script_claim', $id) SET script = $script, event = $event")
        .bind(("id", xlarge_platform::ids::new_id()))
        .bind(("script", id.clone()))
        .bind(("event", event_id))
        .await
        .expect("the claim")
        .check()
        .expect("the claim applied");
    call(&fixture, &owner, "events.drain", serde_json::json!({})).await;

    let talk = call(
        &fixture,
        &owner,
        "talk.on",
        serde_json::json!({ "kind": "product", "id": product_id }),
    )
    .await;
    let times = format!("{talk}").matches("from the claim").count();
    assert_eq!(times, 0, "{talk}");
}

/// A run that stops, and a claim left with no run, are both visible. The
/// claim is only "did not finish" once it is older than ten minutes.
#[tokio::test]
async fn a_lost_run_is_on_the_screen() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let made = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Stops",
            "text": "throw \"no\"",
            "grants": "",
        }),
    )
    .await;
    let id = made["id"].as_str().expect("id").to_string();
    call(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": id, "digest": made["digest"] }),
    )
    .await;
    let (_status, ran) = fixture
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "scripts.run",
                "context": { "id": id },
            }),
            Some(&owner),
        )
        .await;
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("handle");
    handle
        .conn()
        .query(
            "CREATE type::record('script_claim', $old) SET
                 script = $script, event = $old_event, at = time::now() - 11m;
             CREATE type::record('script_claim', $new) SET
                 script = $script, event = $new_event;",
        )
        .bind(("old", xlarge_platform::ids::new_id()))
        .bind(("new", xlarge_platform::ids::new_id()))
        .bind(("script", id.clone()))
        .bind(("old_event", xlarge_platform::ids::new_id()))
        .bind(("new_event", xlarge_platform::ids::new_id()))
        .await
        .expect("the claims")
        .check()
        .expect("the claims applied");
    let shown = call(
        &fixture,
        &owner,
        "scripts.script",
        serde_json::json!({ "id": id }),
    )
    .await;
    let runs = shown["runs"].as_array().expect("runs");
    assert!(
        runs.iter().any(|run| run["ended"] == "error"),
        "the stopped run is missing: {ran} {shown}"
    );
    assert_eq!(
        runs.iter()
            .filter(|run| run["ended"] == "unfinished")
            .count(),
        1,
        "an old claim with no run: {shown}"
    );
}

/// A script is never granted `scripts.*`, and a grant written into the row
/// anyway is still refused when the script calls it.
#[tokio::test]
async fn a_script_is_not_granted_the_scripts_it_could_run() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let code = refused(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Would run itself",
            "text": "1 + 1",
            "grants": "scripts.run",
        }),
    )
    .await;
    assert!(code.contains("scripts.not_for_a_script"), "{code}");

    let text = r#"call("scripts.run", #{ id: "missing" })"#;
    let made = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Stored grant",
            "text": text,
            "grants": "products.get",
        }),
    )
    .await;
    let id = made["id"].as_str().expect("id").to_string();
    call(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": id, "digest": made["digest"] }),
    )
    .await;
    let grants = vec!["scripts.run".to_string()];
    let digest = xlarge_scripts::version_digest(text, &grants);
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("handle");
    handle
        .conn()
        .query(
            "UPDATE script_version SET grants = $grants, digest = $digest WHERE script = $script",
        )
        .bind(("grants", grants))
        .bind(("digest", digest))
        .bind(("script", id.clone()))
        .await
        .expect("the stored grant")
        .check()
        .expect("the stored grant applied");

    let (status, ran) = fixture
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "scripts.run",
                "context": { "id": id },
            }),
            Some(&owner),
        )
        .await;
    assert_eq!(ran["ended"], "refused", "status {status}: {ran}");
}

/// A run that is already three deep does not start another. A person, at
/// depth zero, still runs.
#[tokio::test]
async fn a_run_already_three_deep_is_refused() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let made = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "One plus one",
            "text": "1 + 1",
            "grants": "",
        }),
    )
    .await;
    let id = made["id"].as_str().expect("id").to_string();
    call(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": id, "digest": made["digest"] }),
    )
    .await;

    let handle = fixture.db.tenant(&fixture.tenant).await.expect("handle");
    let signed =
        xlarge_platform::identity::sign_in(&handle, "owner@example.com", &fixture.password)
            .await
            .expect("sign in");
    let ctx =
        xlarge_platform::context::Ctx::open(&fixture.db, &fixture.files, "acme", &signed.token)
            .await
            .expect("a session");
    let registry = crate::modules::registry().expect("the registry");
    let input = serde_json::json!({ "id": id });
    let err = xlarge_platform::event::as_script_depth(
        3,
        registry.call(&ctx, "scripts.run", input.clone()),
    )
    .await
    .expect_err("depth three");
    assert_eq!(err.code, "scripts.too_deep");

    let ran = registry
        .call(&ctx, "scripts.run", input)
        .await
        .expect("a person still runs");
    assert_eq!(ran["ended"], "ok", "{ran}");
}

/// A script is not granted an action that manages people or keys, not even
/// one written into the row afterwards.
#[tokio::test]
async fn a_script_is_not_granted_a_key() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let code = refused(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Would mint a key",
            "text": "1 + 1",
            "grants": "apikeys.add",
        }),
    )
    .await;
    assert!(code.contains("scripts.not_for_a_script"), "{code}");
}

/// A grant of a key written straight into the row is still refused when the
/// script calls it. The handler that would mint the key does not run.
#[tokio::test]
async fn a_stored_grant_of_a_key_is_still_refused() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let text = r#"call("apikeys.add", #{ name: "from a script" })"#;
    let stored = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Key written into the row",
            "text": text,
            "grants": "products.get",
        }),
    )
    .await;
    let stored_id = stored["id"].as_str().expect("id").to_string();
    call(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": stored_id, "digest": stored["digest"] }),
    )
    .await;
    let grants = vec!["apikeys.add".to_string()];
    let digest = xlarge_scripts::version_digest(text, &grants);
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("handle");
    handle
        .conn()
        .query(
            "UPDATE script_version SET grants = $grants, digest = $digest WHERE script = $script",
        )
        .bind(("grants", grants))
        .bind(("digest", digest))
        .bind(("script", stored_id.clone()))
        .await
        .expect("the stored grant")
        .check()
        .expect("the stored grant applied");
    let (status, ran) = fixture
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "scripts.run",
                "context": { "id": stored_id },
            }),
            Some(&owner),
        )
        .await;
    assert_eq!(ran["ended"], "refused", "status {status}: {ran}");
}

/// A subscription names an event this build raises. A dotted name nobody
/// raises is the same refusal as a name with no dot.
#[tokio::test]
async fn a_subscription_names_only_an_event_this_build_raises() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let made = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "On nothing",
            "text": "1 + 1",
            "grants": "",
        }),
    )
    .await;
    let id = made["id"].as_str().expect("id").to_string();
    call(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": id, "digest": made["digest"] }),
    )
    .await;
    for event in ["not.an_event", "nope", "stock.issued"] {
        let code = refused(
            &fixture,
            &owner,
            "scripts.subscribe",
            serde_json::json!({ "id": id, "event": event }),
        )
        .await;
        assert!(code.contains("scripts.no_such_event"), "{event}: {code}");
    }
    call(
        &fixture,
        &owner,
        "scripts.subscribe",
        serde_json::json!({ "id": id, "event": "stock.received" }),
    )
    .await;
}

/// A script is granted only an action that opts in. Money, anything sent out,
/// a signature, consent, policy, a role, a personal mark and the workspace
/// do not, even when the verb looks like a plain record write.
#[test]
fn a_script_may_be_granted_only_what_the_action_marks_safe() {
    let registry = crate::modules::registry().expect("the registry");
    for name in [
        "approvals.update_policy",
        "fields.change",
        "reports.write_schedule",
        "invoice.record_payment",
        "invoice.payment",
        "purchase.record_payment",
        "purchase.payment",
        "payroll.create_run",
        "payroll.change_line",
        "campaigns.record_consent",
        "dealers.update_price",
        "rules.change_row",
        "rules.change_table",
        "talk.write_to",
        "teams.add_member",
        "workspace.takeout",
        "mail.list",
        "documents.signature",
        "documents.file",
        "invoice.ubl",
        "invoice.sheet",
        "expense.pay",
        "pos.complete",
        "pos.receipt",
        "stock.delivery_sheet",
        "stock.lot_label",
        "sales.quote_sheet",
        "employees.link_user",
        "employees.unlinked_accounts",
        "meetings.invite",
    ] {
        let def = registry.get(name).expect(name);
        assert!(!def.script_safe, "{name}");
    }
    for name in ["products.get", "talk.write", "stock.receive"] {
        let def = registry.get(name).expect(name);
        assert!(def.script_safe, "{name}");
    }
    assert!(!registry.get("stock.issue").expect("issue").script_safe);
    assert!(!registry.get("stock.scrap").expect("scrap").script_safe);
    // The mark is the field on the action. Only a daily-work module, or a
    // note on a record, may set it. A safe-looking verb elsewhere stays off.
    const DAILY: &[&str] = &[
        "accounting",
        "appointment",
        "assets",
        "attendance",
        "bank",
        "calibration",
        "campaigns",
        "communication",
        "company_events",
        "content_templates",
        "crm",
        "currency",
        "customer_portal",
        "dealers",
        "departments",
        "documents",
        "emergency",
        "employees",
        "equipment",
        "expense",
        "feedback",
        "helpdesk",
        "invoice",
        "inspection",
        "livechat",
        "lunch",
        "manufacturing",
        "meetings",
        "ohs",
        "okr",
        "partners",
        "personnel",
        "pos",
        "products",
        "project",
        "purchase",
        "quality",
        "recruitment",
        "repair",
        "sales",
        "service",
        "stock",
        "subcontracting",
        "talk",
        "tax",
        "teams",
        "trainings",
        "uom",
        "vehicles",
        "visitors",
        "website",
        "weighbridge",
        "work_orders",
        "workplace",
    ];
    // A vertical's own modules are its daily work (spec 207's module map),
    // and which of their actions are safe is the vertical's to say and test.
    let verticals: Vec<String> = crate::modules::manifests()
        .expect("the manifests")
        .into_iter()
        .filter(|manifest| crate::kinds::in_an_own_group(&manifest.group))
        .map(|manifest| manifest.key)
        .collect();
    for def in registry.iter() {
        if def.script_safe {
            let module = def.name.split('.').next().unwrap_or("");
            assert!(
                DAILY.contains(&module) || verticals.iter().any(|key| key == module),
                "{}",
                def.name
            );
        }
    }
}

/// An action that asks to be confirmed is not grantable. A row that names it
/// anyway is refused before it runs, so the product stays where it was.
#[tokio::test]
async fn a_script_cannot_confirm() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let code = refused(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Archive without a person",
            "text": "1 + 1",
            "grants": "products.archive",
        }),
    )
    .await;
    assert!(code.contains("scripts.not_for_a_script"), "{code}");
    let product = call(
        &fixture,
        &owner,
        "products.create",
        serde_json::json!({ "sku": "SCR-KEY", "name": "Still here", "unit": "KG" }),
    )
    .await;
    let product_id = product["id"].as_str().expect("an id").to_string();
    let version = product["version"].as_i64().expect("a version");
    let text = r#"let mark = "ran"; try { call("products.archive", #{ id: input.id, version: input.version }); mark = "archived"; } catch (err) { mark = "caught " + err; } mark"#;
    let made = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Archive without a person",
            "text": text,
            "grants": "products.get",
        }),
    )
    .await;
    let id = made["id"].as_str().expect("id").to_string();
    call(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": id, "digest": made["digest"] }),
    )
    .await;
    let grants = vec!["products.archive".to_string()];
    let digest = xlarge_scripts::version_digest(text, &grants);
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("handle");
    handle
        .conn()
        .query(
            "UPDATE script_version SET grants = $grants, digest = $digest WHERE script = $script",
        )
        .bind(("grants", grants))
        .bind(("digest", digest))
        .bind(("script", id.clone()))
        .await
        .expect("the stored grant")
        .check()
        .expect("the stored grant applied");
    let (status, ran) = fixture
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "scripts.run",
                "context": { "id": id, "input": { "id": product_id, "version": version } },
            }),
            Some(&owner),
        )
        .await;
    let body = format!("{status} {ran}");
    assert!(body.contains("scripts.needs_the_person"), "{body}");
    let still = call(
        &fixture,
        &owner,
        "products.get",
        serde_json::json!({ "id": product_id }),
    )
    .await;
    assert_eq!(still["archived"], false, "{still}");
}

/// The digest on the screen covers the text and the grants. A draft edited
/// after that screen was opened is not the one the owner approved.
#[tokio::test]
async fn a_draft_edited_after_the_screen_opened_is_refused() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let made = call(
        &fixture,
        &owner,
        "scripts.create",
        serde_json::json!({
            "name": "Opened then edited",
            "text": "1 + 1",
            "grants": "products.get",
        }),
    )
    .await;
    let id = made["id"].as_str().expect("id").to_string();
    let opened = call(
        &fixture,
        &owner,
        "scripts.script",
        serde_json::json!({ "id": id }),
    )
    .await;
    let digest = opened["versions"]
        .as_array()
        .expect("versions")
        .iter()
        .find(|version| version["status"] == "draft")
        .expect("the draft")["digest"]
        .as_str()
        .expect("the digest the screen showed")
        .to_string();
    assert_eq!(opened["digest"].as_str(), Some(digest.as_str()), "{opened}");

    call(
        &fixture,
        &owner,
        "scripts.edit",
        serde_json::json!({
            "id": id,
            "text": "1 + 1",
            "grants": "talk.write",
            "version": opened["version"],
        }),
    )
    .await;
    let code = refused(
        &fixture,
        &owner,
        "scripts.approve",
        serde_json::json!({ "id": id, "digest": digest }),
    )
    .await;
    assert!(code.contains("scripts.stale"), "{code}");
}

/// The owner approves from this screen. The text and the grants are on it,
/// not only in the dialog that edits them.
#[test]
fn the_approval_screen_shows_the_text_and_the_grants() {
    let text = crate::modules::surface("scripts.script").expect("the screen");
    let def = xlarge_catalog::SurfaceDef::parse(text).expect("it parses");
    let reading = def
        .components
        .iter()
        .find(|component| {
            component.component_type == "Detail"
                && component
                    .properties
                    .get("record")
                    .and_then(|value| value.as_str())
                    == Some("/script")
        })
        .expect("a detail of the script");
    let fields: Vec<&str> = reading
        .properties
        .get("rows")
        .and_then(|rows| rows.as_array())
        .expect("rows")
        .iter()
        .filter_map(|row| row.get("field").and_then(|field| field.as_str()))
        .collect();
    assert!(fields.contains(&"text"), "{fields:?}");
    assert!(fields.contains(&"grants"), "{fields:?}");
}

/// A proposal is made and answered even when the bell that would tell the
/// owner cannot be raised; the failure is named in the log (design rule 7).
#[tokio::test]
async fn a_proposal_is_made_even_when_the_owner_cannot_be_told() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    handle
        .conn()
        .query(
            "DEFINE EVENT OVERWRITE test_refuses_notification ON TABLE notification
             WHEN $event = 'CREATE' THEN { THROW '{\"code\":\"test.refused\"}' };",
        )
        .await
        .expect("the event")
        .check()
        .expect("the event is defined");

    let made = call(
        &fixture,
        &owner,
        "scripts.propose",
        serde_json::json!({
            "name": "On receipt",
            "text": r#"call("talk.write", #{ kind: "product", id: "product:missing", screen: "products.product", text: "got it" })"#,
            "grants": "talk.write",
        }),
    )
    .await;
    assert!(made["id"].as_str().is_some(), "{made}");
}
