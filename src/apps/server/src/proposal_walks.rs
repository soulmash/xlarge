//! An agent's call to a gated action is a proposal, and a person decides it
//! (spec 211 §3, questions 2, 3 and 7), walked over the whole build: the call
//! writes one proposal and nothing else; a person with the action's
//! permission approves it and it runs as them, with the proposer in the
//! chain; a person without it, the agent itself and an API key cannot; a
//! rejected proposal runs nothing; one past its seven days expires; and a
//! proposal of one company is not approved from another.
#![cfg(test)]

use std::collections::BTreeMap;

use serde_json::{Value, json};
use xlarge_platform::clock::Clock;
use xlarge_platform::context::Ctx;
use xlarge_platform::identity::Role;

use crate::gate_walks::{call, issued_invoice, lent};
use crate::walk_helpers::{Fixture, ready};

/// Every chain entry, oldest first.
pub(crate) async fn entries(fixture: &Fixture) -> Vec<Value> {
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let mut response = handle
        .conn()
        .query("SELECT * OMIT id FROM audit ORDER BY seq ASC")
        .await
        .expect("a read");
    response.take(0).expect("entries")
}

/// How many rows each table of the workspace holds.
async fn rows(fixture: &Fixture) -> BTreeMap<String, i64> {
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let mut response = handle.conn().query("INFO FOR DB").await.expect("info");
    let info: Option<Value> = response.take(0).expect("info");
    let tables: Vec<String> = info
        .as_ref()
        .and_then(|info| info["tables"].as_object())
        .map(|tables| tables.keys().cloned().collect())
        .unwrap_or_default();
    assert!(tables.len() > 50, "{info:?}");
    let mut counted = BTreeMap::new();
    for table in tables {
        let mut response = handle
            .conn()
            .query("RETURN count(SELECT VALUE id FROM type::table($table))")
            .bind(("table", table.clone()))
            .await
            .expect("a count");
        let count: Option<i64> = response.take(0).expect("a number");
        counted.insert(table, count.unwrap_or(0));
    }
    counted
}

/// One proposal's row, as the database keeps it.
async fn proposal(fixture: &Fixture, id: &str) -> Value {
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let mut response = handle
        .conn()
        .query(
            "SELECT *, record::id(proposed_by) AS proposed_by,
                    IF decided_by = NONE THEN NONE ELSE record::id(decided_by) END AS decided_by
             OMIT id FROM proposal WHERE id = type::record('proposal', $id)",
        )
        .bind(("id", id.to_string()))
        .await
        .expect("a read");
    let found: Vec<Value> = response.take(0).expect("rows");
    found.into_iter().next().expect("the proposal")
}

/// An action through the door, answered whatever the status.
async fn ask(fixture: &Fixture, token: &str, action: &str, context: Value) -> (u16, Value) {
    fixture
        .post(
            json!({ "surfaceId": "", "action": action, "context": context }),
            Some(token),
        )
        .await
}

/// The owner's session, an issued invoice, and the owner's agent under the
/// invoice module's write set, having called `invoice.send`.
struct Proposed {
    fixture: Fixture,
    owner: String,
    owner_id: String,
    agent: Ctx,
    id: String,
}

async fn proposed() -> Proposed {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let invoice = issued_invoice(&fixture, &owner).await;
    propose_on(fixture, owner, invoice).await
}

async fn propose_on(fixture: Fixture, owner: String, invoice: Value) -> Proposed {
    let registry = crate::modules::registry().expect("the build's registry");
    let ctx = Ctx::open(&fixture.db, &fixture.files, fixture.tenant.as_str(), &owner)
        .await
        .expect("the owner's session");
    let agent = ctx.lent_to_an_agent(lent(&fixture, &ctx, "invoice.agent_writes").await);
    let answer = registry
        .call(
            &agent,
            "invoice.send",
            json!({ "id": invoice["id"], "agentReason": "the customer asked for it again" }),
        )
        .await
        .expect("kept as a proposal");
    let id = answer["proposal"].as_str().expect("a proposal").to_string();
    assert_eq!(
        answer,
        json!({ "status": "waiting_for_approval", "proposal": id })
    );
    Proposed {
        owner_id: ctx.actor().to_string(),
        fixture,
        owner,
        agent,
        id,
    }
}

/// **An agent's call to `invoice.send` writes one proposal and nothing
/// else**: no invoice changed, no mail queued; of every table in the
/// workspace only the proposal, its chain entry and the lending's hourly
/// count gained a row.
#[tokio::test]
async fn an_agents_call_to_invoice_send_writes_one_proposal_and_nothing_else() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let invoice = issued_invoice(&fixture, &owner).await;
    let before_invoice = call(
        &fixture,
        &owner,
        "invoice.invoice",
        json!({ "id": invoice["id"] }),
    )
    .await;
    let before = rows(&fixture).await;
    let entries_before = entries(&fixture).await.len();
    let Proposed {
        fixture,
        owner,
        owner_id,
        id,
        ..
    } = propose_on(fixture, owner, invoice.clone()).await;

    let after = rows(&fixture).await;
    let mut changed: BTreeMap<&str, i64> = BTreeMap::new();
    for (table, count) in &after {
        let was = before.get(table).copied().unwrap_or(0);
        if *count != was {
            changed.insert(table.as_str(), count - was);
        }
    }
    // The lending the consent screen would have written, and the hour's
    // count of its calls: the test's setting, not the call's work.
    assert_eq!(changed.remove("lending"), Some(1));
    let lending_use = changed.remove("lending_use");
    assert!(matches!(lending_use, None | Some(1)), "{lending_use:?}");
    assert_eq!(
        changed,
        BTreeMap::from([("audit", 1), ("proposal", 1)]),
        "only the proposal and its entry"
    );
    let now_invoice = call(
        &fixture,
        &owner,
        "invoice.invoice",
        json!({ "id": invoice["id"] }),
    )
    .await;
    assert_eq!(now_invoice, before_invoice, "the invoice is as it was");

    let row = proposal(&fixture, &id).await;
    assert_eq!(row["action"], "invoice.send");
    assert_eq!(row["permission"], "invoice.write");
    assert_eq!(row["gate"], "outgoing");
    assert_eq!(row["state"], "waiting");
    assert_eq!(row["reason"], "the customer asked for it again");
    assert_eq!(
        row["input"],
        json!({ "id": invoice["id"] }),
        "the reason is not the input"
    );
    assert_eq!(row["proposed_by"], owner_id);
    assert_eq!(row["lending"], "lent_invoice_agent_writes");
    assert_eq!(row["workspace"], fixture.tenant.as_str());
    assert_eq!(row["company"], "the");
    let created: chrono::DateTime<chrono::Utc> =
        serde_json::from_value(row["created_at"].clone()).expect("a time");
    let expires: chrono::DateTime<chrono::Utc> =
        serde_json::from_value(row["expires_at"].clone()).expect("a time");
    assert_eq!(expires - created, chrono::Duration::days(7));

    let all = entries(&fixture).await;
    assert_eq!(all.len(), entries_before + 1);
    let entry = all.last().expect("the proposal's entry");
    assert_eq!(entry["action"], "invoice.send");
    assert_eq!(entry["kind"], "agent");
    assert_eq!(entry["actor"], owner_id);
    assert_eq!(entry["lending"], "lent_invoice_agent_writes");
    assert_eq!(entry["subject_kind"], "proposal");
    assert_eq!(entry["subject_id"], id.as_str());
    assert_eq!(entry["after"]["status"], "waiting_for_approval");
    assert_eq!(row["entry"], entry["seq"], "the proposal names its entry");
}

/// **A person with the permission approves, and the action runs as them**:
/// an accountant sees the proposal waiting, approves it, and the invoice is
/// mailed with the accountant as the actor. The approval's entry names the
/// proposal's entry and the proposer.
#[tokio::test]
async fn a_person_with_the_permission_approves_and_it_runs_as_the_approver() {
    let Proposed {
        fixture,
        owner_id,
        id,
        ..
    } = proposed().await;
    let accountant = fixture.joins(Role::Accountant).await;
    let listed = call(&fixture, &accountant, "agents.proposals", json!({})).await;
    let waiting = listed["proposals"].as_array().expect("a list");
    assert_eq!(waiting.len(), 1, "{listed}");
    assert_eq!(waiting[0]["id"], id.as_str());
    assert_eq!(waiting[0]["action"], "invoice.send");
    assert_eq!(waiting[0]["reason"], "the customer asked for it again");

    let approved = call(
        &fixture,
        &accountant,
        "agents.proposal_approve",
        json!({ "proposal": id }),
    )
    .await;
    assert_eq!(approved["decision"], "approved", "{approved}");
    assert_eq!(approved["ran"], "done", "{approved}");
    assert_eq!(
        approved["answer"]["address"], "ayse@example.com",
        "{approved}"
    );
    assert_eq!(approved["proposer"], owner_id);

    let row = proposal(&fixture, &id).await;
    assert_eq!(row["state"], "approved");
    assert_eq!(row["ran"], "done");
    let approver = row["decided_by"].as_str().expect("an approver").to_string();
    assert_ne!(approver, owner_id);

    let all = entries(&fixture).await;
    let proposed_at = all
        .iter()
        .find(|entry| entry["action"] == "invoice.send" && entry["kind"] == "agent")
        .expect("the proposal's entry");
    let approval = all
        .iter()
        .find(|entry| entry["action"] == "agents.proposal_approve")
        .expect("the approval's entry");
    assert_eq!(approval["actor"], approver);
    assert_eq!(approval["kind"], "person");
    assert_eq!(approval["subject_kind"], "proposal");
    assert_eq!(approval["subject_id"], id.as_str());
    assert_eq!(
        approval["after"]["proposalEntry"], proposed_at["seq"],
        "linked by id"
    );
    assert_eq!(approval["after"]["proposer"], owner_id);
    let sent = all
        .iter()
        .rev()
        .find(|entry| entry["action"] == "invoice.send")
        .expect("the send's own entry");
    assert_eq!(sent["actor"], approver, "it ran as the approver");
    assert_eq!(sent["kind"], "person");
    assert!(sent["seq"].as_i64() > approval["seq"].as_i64());

    let listed = call(&fixture, &accountant, "agents.proposals", json!({})).await;
    assert_eq!(
        listed["proposals"],
        json!([]),
        "decided, so no longer waiting"
    );
}

/// **A person without the permission is refused**, is not shown it, and the
/// proposal still waits.
#[tokio::test]
async fn a_person_without_the_permission_is_refused_and_it_still_waits() {
    let Proposed { fixture, id, .. } = proposed().await;
    let staff = fixture.joins(Role::Staff).await;
    let listed = call(&fixture, &staff, "agents.proposals", json!({})).await;
    assert_eq!(listed["proposals"], json!([]), "{listed}");
    for action in ["agents.proposal_approve", "agents.proposal_reject"] {
        let (status, refused) = ask(&fixture, &staff, action, json!({ "proposal": id })).await;
        assert_eq!(status, 403, "{action}: {refused}");
        assert_eq!(refused["code"], "action.not_allowed", "{action}");
    }
    assert_eq!(proposal(&fixture, &id).await["state"], "waiting");
}

/// **The agent cannot approve or reject**: not under its lending (the
/// `agents.` actions are never lent), and not as a whole-authority
/// agent of the same person.
#[tokio::test]
async fn the_proposers_own_agent_cannot_approve_or_reject() {
    let Proposed {
        fixture,
        agent,
        id,
        owner,
        ..
    } = proposed().await;
    let registry = crate::modules::registry().expect("the build's registry");
    let whole = Ctx::open(&fixture.db, &fixture.files, fixture.tenant.as_str(), &owner)
        .await
        .expect("the owner's session")
        .as_an_agent();
    for action in ["agents.proposal_approve", "agents.proposal_reject"] {
        let refused = registry
            .call(&agent, action, json!({ "proposal": id }))
            .await
            .expect_err("an agent never decides");
        assert_eq!(refused.code, "agent.not_lent", "{action}");
        let refused = registry
            .call(&whole, action, json!({ "proposal": id }))
            .await
            .expect_err("an agent never decides");
        assert_eq!(refused.code, "identity.person_only", "{action}");
    }
    assert_eq!(proposal(&fixture, &id).await["state"], "waiting");
}

/// **An API key cannot approve**, though its person could: a key is not a
/// person at a keyboard.
#[tokio::test]
async fn an_api_key_session_cannot_approve() {
    let Proposed {
        fixture, owner, id, ..
    } = proposed().await;
    let made = call(
        &fixture,
        &owner,
        "apikeys.add",
        json!({ "name": "Accounting", "person": "owner@example.com" }),
    )
    .await;
    let key = made["secret"].as_str().expect("a secret").to_string();
    let (status, refused) = ask(
        &fixture,
        &key,
        "agents.proposal_approve",
        json!({ "proposal": id }),
    )
    .await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["code"], "identity.person_only");
    assert_eq!(proposal(&fixture, &id).await["state"], "waiting");
}

/// **An approval after seven days is refused**, and the proposal reads
/// expired, with the machine's entry in the chain naming it.
#[tokio::test]
async fn an_approval_after_seven_days_is_refused_and_the_proposal_reads_expired() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let invoice = issued_invoice(&fixture, &owner).await;
    // Made eight days ago, by the workspace's clock.
    fixture.db.set_clock(Clock::days_ahead(-8));
    let Proposed {
        fixture, owner, id, ..
    } = propose_on(fixture, owner, invoice).await;
    fixture.db.set_clock(Clock::System);

    let (status, refused) = ask(
        &fixture,
        &owner,
        "agents.proposal_approve",
        json!({ "proposal": id }),
    )
    .await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["code"], "agents.proposal_expired");
    let row = proposal(&fixture, &id).await;
    assert_eq!(row["state"], "expired");
    assert!(row["decided_by"].is_null(), "{row}");
    let expired = entries(&fixture)
        .await
        .into_iter()
        .find(|entry| entry["action"] == "agents.proposal_expired")
        .expect("the expiry in the chain");
    assert_eq!(expired["kind"], "system");
    assert_eq!(expired["subject_id"], id.as_str());
    let (_, again) = ask(
        &fixture,
        &owner,
        "agents.proposal_approve",
        json!({ "proposal": id }),
    )
    .await;
    assert_eq!(again["code"], "agents.proposal_decided", "{again}");
}

/// **A rejected proposal runs nothing**: no mail, no send recorded, and it
/// cannot be approved afterwards. The person the agent acts for may decide
/// their own agent's proposal (question 2).
#[tokio::test]
async fn a_rejected_proposal_runs_nothing() {
    let Proposed {
        fixture,
        owner,
        owner_id,
        id,
        ..
    } = proposed().await;
    let before = rows(&fixture).await;
    let rejected = call(
        &fixture,
        &owner,
        "agents.proposal_reject",
        json!({ "proposal": id }),
    )
    .await;
    assert_eq!(rejected["decision"], "rejected", "{rejected}");
    assert!(rejected.get("ran").is_none(), "{rejected}");
    let row = proposal(&fixture, &id).await;
    assert_eq!(row["state"], "rejected");
    assert_eq!(row["decided_by"], owner_id);
    assert!(row["ran"].is_null());
    let (status, refused) = ask(
        &fixture,
        &owner,
        "agents.proposal_approve",
        json!({ "proposal": id }),
    )
    .await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["code"], "agents.proposal_decided");
    let after = rows(&fixture).await;
    for table in ["mail", "invoice_sent"] {
        assert_eq!(after.get(table), before.get(table), "{table}");
    }
    assert!(
        !entries(&fixture)
            .await
            .iter()
            .any(|entry| entry["action"] == "invoice.send" && entry["kind"] == "person"),
        "the send never ran"
    );
}

/// **A proposal of one company cannot be approved from another**: the owner
/// working in the second company is refused, and approves it once back in
/// the first.
#[tokio::test]
async fn a_proposal_of_company_a_cannot_be_approved_from_company_b() {
    let Proposed {
        fixture, owner, id, ..
    } = proposed().await;
    call(
        &fixture,
        &owner,
        "identity.add_company",
        json!({ "id": "north", "name": "North" }),
    )
    .await;
    call(
        &fixture,
        &owner,
        "shell.set_company",
        json!({ "company": "north" }),
    )
    .await;
    let listed = call(&fixture, &owner, "agents.proposals", json!({})).await;
    assert_eq!(listed["proposals"], json!([]), "{listed}");
    let (status, refused) = ask(
        &fixture,
        &owner,
        "agents.proposal_approve",
        json!({ "proposal": id }),
    )
    .await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["code"], "agents.proposal_of_another_company");
    assert_eq!(proposal(&fixture, &id).await["state"], "waiting");

    call(
        &fixture,
        &owner,
        "shell.set_company",
        json!({ "company": "the" }),
    )
    .await;
    let approved = call(
        &fixture,
        &owner,
        "agents.proposal_approve",
        json!({ "proposal": id }),
    )
    .await;
    assert_eq!(approved["ran"], "done", "{approved}");
}

/// Run one statement straight at the database, as a second caller that never
/// passed through `proposal.rs` would, and answer its refusal code.
async fn straight(fixture: &Fixture, statement: &str, id: &str) -> Option<String> {
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let outcome = handle
        .conn()
        .query(statement)
        .bind(("id", id.to_string()))
        .await
        .expect("sent")
        .check();
    outcome.err().map(|err| {
        let text = err.to_string();
        [
            "agents.proposal_seven_days",
            "agents.proposal_expired",
            "agents.proposal_decided",
            "agents.proposal_kept",
            "agents.proposal_starts_waiting",
        ]
        .iter()
        .find(|code| text.contains(*code))
        .map_or(text.clone(), |code| code.to_string())
    })
}

/// **The rules hold in the schema, not only on the path**: written straight
/// to the database, a proposal with other than seven days, one approved past
/// its days, one decided twice, and one deleted are all refused.
#[tokio::test]
async fn the_database_holds_the_seven_days_and_a_decision_given_once() {
    let Proposed {
        fixture,
        owner_id,
        id,
        ..
    } = proposed().await;
    let made = format!(
        "CREATE proposal:other SET action = 'invoice.send', permission = 'invoice.write',
            gate = 'outgoing', input = {{}}, reason = '', workspace = 'w',
            proposed_by = type::record('app_user', '{owner_id}'),
            created_at = time::now(), expires_at = time::now() + 8d"
    );
    assert_eq!(
        straight(&fixture, &made, &id).await.as_deref(),
        Some("agents.proposal_seven_days")
    );
    let late = format!(
        "UPDATE type::record('proposal', $id) SET state = 'approved',
            decided_by = type::record('app_user', '{owner_id}'), resolved_at = expires_at"
    );
    assert_eq!(
        straight(&fixture, &late, &id).await.as_deref(),
        Some("agents.proposal_expired")
    );
    let early = "UPDATE type::record('proposal', $id) SET state = 'expired',
                 resolved_at = created_at";
    assert!(
        straight(&fixture, early, &id).await.is_some(),
        "not yet expired"
    );
    let rejected = format!(
        "UPDATE type::record('proposal', $id) SET state = 'rejected',
            decided_by = type::record('app_user', '{owner_id}'), resolved_at = created_at + 1h"
    );
    assert_eq!(straight(&fixture, &rejected, &id).await, None);
    let again = "UPDATE type::record('proposal', $id) SET state = 'approved'";
    assert_eq!(
        straight(&fixture, again, &id).await.as_deref(),
        Some("agents.proposal_decided")
    );
    let gone = "DELETE type::record('proposal', $id)";
    assert_eq!(
        straight(&fixture, gone, &id).await.as_deref(),
        Some("agents.proposal_kept")
    );
}

/// **The person who decides sees what would be sent**:
/// the number an SMS goes to and the words of a WhatsApp reply
/// stand in the list as the agent sent them, for a person who may approve.
/// The chain keeps them hidden, and an agent reading the same list for its
/// person is shown them as the chain shows them.
#[tokio::test]
async fn the_approver_sees_the_recipient_and_the_words_and_the_chain_does_not() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let agent = crate::gate_walks::local_agent(&fixture).await;
    let sms = call(
        &fixture,
        &agent,
        "communication.sms_send",
        json!({ "to": "+905551112233", "body": "Your order is ready" }),
    )
    .await;
    let reply = call(
        &fixture,
        &agent,
        "crm.send_whatsapp",
        json!({ "lead": "l1", "text": "We can deliver on Friday" }),
    )
    .await;
    let ids = [&sms, &reply].map(|answer| answer["proposal"].as_str().expect("an id").to_string());

    let listed = call(&fixture, &owner, "agents.proposals", json!({})).await;
    let shown = |listed: &Value, id: &str| -> Value {
        listed["proposals"]
            .as_array()
            .expect("a list")
            .iter()
            .find(|one| one["id"] == id)
            .unwrap_or_else(|| panic!("{id} is not listed: {listed}"))["input"]
            .clone()
    };
    assert_eq!(shown(&listed, &ids[0])["to"], "+905551112233", "{listed}");
    assert_eq!(shown(&listed, &ids[0])["body"], "Your order is ready");
    assert_eq!(shown(&listed, &ids[1])["text"], "We can deliver on Friday");

    let to_the_agent = call(&fixture, &agent, "agents.proposals", json!({})).await;
    assert_eq!(shown(&to_the_agent, &ids[0])["to"], "[personal]");
    assert_eq!(shown(&to_the_agent, &ids[1])["text"], "[personal]");

    let chain = serde_json::to_string(&entries(&fixture).await).expect("text");
    assert!(!chain.contains("+905551112233"), "{chain}");
    assert!(!chain.contains("We can deliver on Friday"), "{chain}");
}
