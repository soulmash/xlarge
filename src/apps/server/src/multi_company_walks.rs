//! The company switcher through the door (spec 189). A new journal entry, a
//! new invoice and a new fixed asset are written in the session's current
//! company. A person who belongs only to one company cannot switch to another.
#![cfg(test)]

use serde_json::{Value, json};
use xlarge_platform::identity::{self, NewUser, Role};

use crate::walk_helpers::{Fixture, ready};

async fn ask(fixture: &Fixture, token: &str, action: &str, context: Value) -> (u16, Value) {
    fixture
        .post(
            json!({ "surfaceId": "", "action": action, "context": context }),
            Some(token),
        )
        .await
}

async fn call(fixture: &Fixture, token: &str, action: &str, context: Value) -> Value {
    let (status, answer) = ask(fixture, token, action, context).await;
    assert_eq!(status, 200, "{action}: {answer}");
    answer
}

async fn company_on(fixture: &Fixture, statement: &str, value: &str) -> String {
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let mut response = handle
        .conn()
        .query(statement)
        .bind(("value", value.to_string()))
        .await
        .expect("a read");
    let found: Vec<String> = response.take(0).expect("rows");
    assert_eq!(found.len(), 1, "{statement} -> {found:?}");
    found.into_iter().next().expect("one company")
}

#[tokio::test]
async fn a_switch_writes_the_journal_the_invoice_and_the_asset_in_that_company() {
    let server = ready().await;
    let owner = server.owner().await;
    let before = call(
        &server,
        &owner,
        "accounting.add_simple_entry",
        json!({
            "description": "cash in the first company",
            "debitAccount": "100",
            "creditAccount": "102",
            "amount": "10"
        }),
    )
    .await;
    assert!(before["id"].is_string());

    let added = call(
        &server,
        &owner,
        "identity.add_company",
        json!({ "id": "north", "name": "North" }),
    )
    .await;
    assert_eq!(added["id"], "north");
    assert_eq!(added["name"], "North");
    let described = call(&server, &owner, "shell.describe", json!({})).await;
    assert_eq!(described["currentCompany"], "the");
    let companies = described["companies"].as_array().expect("companies");
    assert_eq!(companies.len(), 2);

    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let staff = identity::create_user(
        &handle,
        NewUser {
            email: "staff@example.com".into(),
            name: "Staff".into(),
            role: Role::Staff,
            password: Some("a long enough password".into()),
        },
    )
    .await
    .expect("a staff account");
    identity::add_company_member(&handle, "the", &staff.id)
        .await
        .expect("a member of the first company");
    let staff_token = server
        .sign_in("staff@example.com", "a long enough password")
        .await;
    let (status, refused) = ask(
        &server,
        &staff_token,
        "shell.set_company",
        json!({ "company": "north" }),
    )
    .await;
    assert_ne!(status, 200, "{refused}");
    assert_eq!(refused["code"], "identity.not_in_company");

    let switched = call(
        &server,
        &owner,
        "shell.set_company",
        json!({ "company": "north" }),
    )
    .await;
    assert_eq!(switched["currentCompany"], "north");
    let described = call(&server, &owner, "shell.describe", json!({})).await;
    assert_eq!(described["currentCompany"], "north");

    call(
        &server,
        &owner,
        "accounting.add_simple_entry",
        json!({
            "description": "cash in the north",
            "debitAccount": "100",
            "creditAccount": "102",
            "amount": "30"
        }),
    )
    .await;
    let partner = call(
        &server,
        &owner,
        "partners.create",
        json!({
            "name": "North Customer",
            "kind": "customer",
            "taxNumber": "10000000146",
            "email": "north@example.com",
            "phone": "0532 000 00 00",
            "address": "North Street 1",
            "city": "Istanbul"
        }),
    )
    .await;
    let invoice = call(
        &server,
        &owner,
        "invoice.create",
        json!({ "partner": partner["id"] }),
    )
    .await;
    let asset = call(
        &server,
        &owner,
        "assets.create",
        json!({
            "code": "NB-1",
            "name": "North bench",
            "category": "computers",
            "acquiredOn": "2026-09-30",
            "cost": "12000.00",
            "lifeMonths": 36
        }),
    )
    .await;

    assert_eq!(
        company_on(
            &server,
            "SELECT VALUE record::id(company) FROM journal_entry WHERE description = $value AND (ledger ?? 'VUK') = 'VUK'",
            "cash in the first company",
        )
        .await,
        "the"
    );
    assert_eq!(
        company_on(
            &server,
            "SELECT VALUE record::id(company) FROM journal_entry WHERE description = $value AND (ledger ?? 'VUK') = 'VUK'",
            "cash in the north",
        )
        .await,
        "north"
    );
    let invoice_id = invoice["id"].as_str().expect("an invoice");
    assert_eq!(
        company_on(
            &server,
            "SELECT VALUE record::id(company) FROM invoice WHERE record::id(id) = $value",
            invoice_id,
        )
        .await,
        "north"
    );
    let asset_id = asset["id"].as_str().expect("an asset");
    assert_eq!(
        company_on(
            &server,
            "SELECT VALUE record::id(company) FROM fixed_asset WHERE record::id(id) = $value",
            asset_id,
        )
        .await,
        "north"
    );
}

/// A record's conversation and its history are for the people of the record's
/// company. A manager of the first company reads
/// neither of north's entry, writes nothing on it and is not told of it, and
/// an owner's delegation, which widens what they may do, changes none of that.
#[tokio::test]
async fn a_records_conversation_and_history_stay_in_its_company() {
    let server = ready().await;
    let owner = server.owner().await;
    call(
        &server,
        &owner,
        "identity.add_company",
        json!({ "id": "north", "name": "North" }),
    )
    .await;
    call(
        &server,
        &owner,
        "shell.set_company",
        json!({ "company": "north" }),
    )
    .await;
    let entry = call(
        &server,
        &owner,
        "accounting.add_simple_entry",
        json!({
            "description": "cash in the north",
            "debitAccount": "100",
            "creditAccount": "102",
            "amount": "30"
        }),
    )
    .await;

    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let owner_id = identity::get_user(&handle, "owner@example.com")
        .await
        .expect("the owner")
        .id;
    let mut tokens = Vec::new();
    let mut ids = Vec::new();
    for (email, company) in [
        ("first@example.com", "the"),
        ("north@example.com", "north"),
        ("lent@example.com", "the"),
    ] {
        tokens.push(server.joins_as(email, Role::Manager).await);
        let id = identity::get_user(&handle, email)
            .await
            .expect("a manager")
            .id;
        identity::add_company_member(&handle, company, &id)
            .await
            .expect("a member");
        ids.push(id);
    }
    handle
        .conn()
        .query("UPDATE type::record('app_user', $id) SET delegation = { owner: $owner }")
        .bind(("id", ids[2].clone()))
        .bind(("owner", owner_id))
        .await
        .expect("a delegation")
        .check()
        .expect("a delegation");

    let on = json!({ "kind": "journal_entry", "id": entry["id"] });
    let write = |text: &str, tell: Vec<&String>| {
        json!({ "kind": "journal_entry", "id": entry["id"], "screen": "accounting.entry",
                "label": "Cash", "text": text, "tell": tell })
    };

    // North's manager reads both, and is among those who may be told; the
    // first company's are not.
    let around = call(&server, &owner, "talk.about", on.clone()).await;
    let people = around["people"].to_string();
    assert!(people.contains(&ids[1]), "{people}");
    assert!(!people.contains(&ids[0]), "{people}");
    assert!(!people.contains(&ids[2]), "{people}");
    let (_, refused) = ask(&server, &owner, "talk.write", write("Look?", vec![&ids[0]])).await;
    assert_eq!(refused["code"], "talk.may_not_be_told", "{refused}");
    let written = call(
        &server,
        &owner,
        "talk.write",
        write("Is it right?", vec![&ids[1]]),
    )
    .await;
    assert_eq!(written["told"], 1);
    let read = call(&server, &tokens[1], "talk.on", on.clone()).await;
    assert_eq!(read["rows"][0]["text"], "Is it right?");
    let history = call(&server, &tokens[1], "audit.history", on.clone()).await;
    assert_eq!(
        history["rows"][0]["action"], "accounting.add_simple_entry",
        "{history}"
    );

    // The first company's managers, one holding the owner's delegation, are
    // answered as they are for an entry that does not exist.
    let nowhere = json!({ "kind": "journal_entry", "id": "01NOSUCHENTRY" });
    for token in [&tokens[0], &tokens[2]] {
        for asked in [&on, &nowhere] {
            for action in ["talk.on", "talk.about"] {
                let (status, refused) = ask(&server, token, action, asked.clone()).await;
                assert_eq!(
                    (status, refused["code"].as_str()),
                    (404, Some("talk.no_such_record")),
                    "{action}: {refused}"
                );
            }
            let (status, refused) = ask(&server, token, "audit.history", asked.clone()).await;
            assert_eq!(
                (status, refused["code"].as_str()),
                (403, Some("audit.not_yours_to_read")),
                "{refused}"
            );
        }
        let talk_id = format!("r_journal_entry_{}", entry["id"].as_str().expect("an id"));
        let (status, refused) = ask(&server, token, "talk.one", json!({ "id": talk_id })).await;
        assert_eq!(status, 404, "{refused}");
        let (status, refused) = ask(&server, token, "talk.write", write("Hello", vec![])).await;
        assert_eq!(status, 404, "{refused}");
    }

    // Somebody in the conversation who has left the company hears no more.
    handle
        .conn()
        .query(
            "UPDATE company_member SET company = company:the
             WHERE user = type::record('app_user', $id)",
        )
        .bind(("id", ids[1].clone()))
        .await
        .expect("moved")
        .check()
        .expect("moved");
    let written = call(&server, &owner, "talk.write", write("And now?", vec![])).await;
    assert_eq!(written["told"], 0);
}
