//! People talking (spec 077), through the product's own doors: a record's
//! conversation for whoever may read the record's history and nobody else,
//! the people named told once while unread, the record's screen following its
//! conversation; two people's for the two alone, after the rule is accepted;
//! a message taken back by its writer alone; an agent refused.
#![cfg(test)]

use xlarge_platform::identity::Role;

use crate::walk_helpers::{Fixture, ready, seen_on};

/// An action as this person: its status and answer.
async fn ask(
    fixture: &Fixture,
    token: &str,
    action: &str,
    context: serde_json::Value,
) -> (u16, serde_json::Value) {
    fixture
        .post(
            serde_json::json!({ "surfaceId": "", "action": action, "context": context }),
            Some(token),
        )
        .await
}

/// An action as this person, which has to succeed.
async fn call(
    fixture: &Fixture,
    token: &str,
    action: &str,
    context: serde_json::Value,
) -> serde_json::Value {
    let (status, answer) = ask(fixture, token, action, context).await;
    assert_eq!(status, 200, "{action}: {answer}");
    answer
}

/// An account's id, by its address.
async fn account(fixture: &Fixture, owner: &str, email: &str) -> String {
    let people = call(
        fixture,
        owner,
        "identity.list",
        serde_json::json!({ "limit": 200 }),
    )
    .await;
    people["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|person| person["email"] == email)
        .and_then(|person| person["id"].as_str())
        .expect("the account")
        .to_string()
}

/// The notices about conversations this person has not read.
async fn told(fixture: &Fixture, token: &str) -> Vec<serde_json::Value> {
    let bell = call(fixture, token, "notify.list", serde_json::json!({})).await;
    bell["rows"]
        .as_array()
        .or_else(|| bell.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|notice| {
            notice["code"]
                .as_str()
                .is_some_and(|code| code.starts_with("talk."))
        })
        .collect()
}

#[tokio::test]
async fn a_record_s_conversation_is_for_whoever_may_read_its_history() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let ayse = fixture.joins_as("ayse@example.com", Role::Staff).await;
    let mehmet = fixture.joins_as("mehmet@example.com", Role::Manager).await;
    let narrowed = fixture.joins_as("narrowed@example.com", Role::Staff).await;
    call(
        &fixture,
        &owner,
        "identity.set_modules",
        serde_json::json!({ "email": "narrowed@example.com", "modules": ["products"] }),
    )
    .await;
    let mehmet_id = account(&fixture, &owner, "mehmet@example.com").await;
    let narrowed_id = account(&fixture, &owner, "narrowed@example.com").await;
    let partner = call(
        &fixture,
        &owner,
        "partners.create",
        serde_json::json!({ "name": "Acme Kimya", "kind": "customer" }),
    )
    .await;
    let id = partner["id"].as_str().expect("an id").to_string();
    let on = serde_json::json!({ "kind": "partner", "id": id });

    // Who may be told: those who may read a partner, never the narrowed one.
    let around = call(&fixture, &ayse, "talk.about", on.clone()).await;
    let people = around["people"].to_string();
    assert!(people.contains(&mehmet_id), "{people}");
    assert!(!people.contains(&narrowed_id), "{people}");
    assert_eq!(around["follow"]["record"], format!("talk:r_partner_{id}"));
    assert_eq!(around["unread"], false);

    // Ayse writes, naming Mehmet; telling the narrowed person is refused.
    let write = |text: &str, tell: Vec<String>| {
        serde_json::json!({ "kind": "partner", "id": id, "screen": "partners.partner",
                            "label": "Acme Kimya", "text": text, "tell": tell })
    };
    let (status, refused) = ask(
        &fixture,
        &ayse,
        "talk.write",
        write("Look?", vec![narrowed_id.clone()]),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("talk.may_not_be_told")),
        "{refused}"
    );
    let written = call(
        &fixture,
        &ayse,
        "talk.write",
        write("Is the contract signed?", vec![mehmet_id.clone()]),
    )
    .await;
    assert_eq!(written["told"], 1);
    let notices = told(&fixture, &mehmet).await;
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0]["code"], "talk.wrote_on");

    // Mehmet reads it: it is his to read, and the notice goes once he has.
    let read = call(&fixture, &mehmet, "talk.on", on.clone()).await;
    assert_eq!(read["rows"][0]["text"], "Is the contract signed?");
    assert_eq!(read["rows"][0]["mine"], false);
    assert_eq!(
        call(&fixture, &mehmet, "talk.about", on.clone()).await["unread"],
        true
    );
    call(
        &fixture,
        &mehmet,
        "talk.seen",
        serde_json::json!({ "id": format!("r_partner_{id}") }),
    )
    .await;
    assert_eq!(
        call(&fixture, &mehmet, "talk.about", on.clone()).await["unread"],
        false
    );
    assert!(told(&fixture, &mehmet).await.is_empty());

    // The narrowed person may not read it, nor learn whether a partner is
    // there: the same refusal for one that does not exist.
    for asked in [
        on.clone(),
        serde_json::json!({ "kind": "partner", "id": "01NOSUCHPARTNER" }),
    ] {
        let (status, refused) = ask(&fixture, &narrowed, "talk.on", asked).await;
        assert_eq!(
            (status, refused["code"].as_str()),
            (403, Some("audit.not_yours_to_read"))
        );
    }
    let (status, refused) = ask(&fixture, &narrowed, "talk.write", write("Hello", vec![])).await;
    assert_eq!(status, 403, "{refused}");
    // Somebody who may read partners asks for one that is not there.
    let (status, refused) = ask(
        &fixture,
        &ayse,
        "talk.on",
        serde_json::json!({ "kind": "partner", "id": "01NOSUCHPARTNER" }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (404, Some("talk.no_such_record"))
    );

    // An agent acting for Mehmet reads nothing of it and writes nothing (A28).
    let as_an_agent = xlarge_platform::context::Ctx::open(
        &fixture.db,
        &fixture.files,
        fixture.tenant.as_str(),
        &mehmet,
    )
    .await
    .expect("his context")
    .as_an_agent();
    let registry = crate::modules::registry().expect("the registry");
    for (action, input) in [
        ("talk.on", on.clone()),
        ("talk.write", write("For him", vec![])),
    ] {
        let refused = registry
            .call(&as_an_agent, action, input)
            .await
            .expect_err("refused");
        assert_eq!(refused.status, 403, "{action}: {refused:?}");
    }

    // The screen follows its conversation, and shows its card.
    let (status, screen) = ask(
        &fixture,
        &mehmet,
        "screen:partners.partner",
        serde_json::json!({ "id": id }),
    )
    .await;
    assert_eq!(status, 200, "{screen}");
    assert!(
        screen.to_string().contains(&format!("talk:r_partner_{id}")),
        "{screen}"
    );

    // Only its writer takes a message back.
    let message = written["message"]["id"].clone();
    let (status, refused) = ask(
        &fixture,
        &mehmet,
        "talk.take_back",
        serde_json::json!({ "id": message }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (403, Some("talk.not_yours")),
        "{refused}"
    );
    call(
        &fixture,
        &ayse,
        "talk.take_back",
        serde_json::json!({ "id": message }),
    )
    .await;
    let read = call(&fixture, &mehmet, "talk.on", on).await;
    assert_eq!(read["rows"][0]["takenBack"], true);
    assert!(read["rows"][0]["text"].is_null());

    // What the screen saw of its conversation (spec 140): the same however
    // often it is drawn, and another once somebody writes, so a stream opened
    // after a message knows it missed one.
    let drawn = || {
        ask(
            &fixture,
            &mehmet,
            "screen:partners.partner",
            serde_json::json!({ "id": id }),
        )
    };
    let (_, first) = drawn().await;
    let (_, again) = drawn().await;
    let saw = seen_on(&first).expect("the screen says what it saw");
    assert_eq!(seen_on(&again).as_deref(), Some(saw.as_str()));
    call(&fixture, &ayse, "talk.write", write("Once more", vec![])).await;
    let (_, after) = drawn().await;
    assert_ne!(seen_on(&after).as_deref(), Some(saw.as_str()));
}

#[tokio::test]
async fn two_people_write_after_the_rule_and_nobody_else_reads_them() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let ayse = fixture.joins_as("ayse@example.com", Role::Staff).await;
    let mehmet = fixture.joins_as("mehmet@example.com", Role::Staff).await;
    let ayse_id = account(&fixture, &owner, "ayse@example.com").await;
    let mehmet_id = account(&fixture, &owner, "mehmet@example.com").await;

    // The colleagues she may write to: everybody but herself.
    let people = call(&fixture, &ayse, "talk.people", serde_json::json!({})).await;
    assert!(people["people"].to_string().contains(&mehmet_id));
    assert!(!people["people"].to_string().contains(&ayse_id));

    // Not before the rule is accepted, as it is worded now.
    let mine = call(&fixture, &ayse, "talk.mine", serde_json::json!({})).await;
    assert_eq!(mine["rule"]["accepted"], false);
    let to = serde_json::json!({ "to": mehmet_id, "text": "Lunch at one?" });
    let (status, refused) = ask(&fixture, &ayse, "talk.write_to", to.clone()).await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (409, Some("talk.rule_not_accepted")),
        "{refused}"
    );
    let version = mine["rule"]["version"].clone();
    let accepted = call(
        &fixture,
        &ayse,
        "talk.accept_rule",
        serde_json::json!({ "version": version }),
    )
    .await;
    assert_eq!(accepted["rule"]["accepted"], true);
    assert!(!accepted["rule"]["acceptedAt"].is_null());

    let written = call(&fixture, &ayse, "talk.write_to", to).await;
    let talk = written["talk"]
        .as_str()
        .expect("a conversation")
        .to_string();
    let notices = told(&fixture, &mehmet).await;
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0]["code"], "talk.wrote_to_you");
    assert_eq!(notices[0]["link"], format!("chat:{talk}"));
    let his = call(&fixture, &mehmet, "talk.mine", serde_json::json!({})).await;
    assert_eq!(his["rows"][0]["other"]["id"], ayse_id.as_str());
    assert_eq!(his["rows"][0]["unread"], true);
    let one = call(
        &fixture,
        &mehmet,
        "talk.one",
        serde_json::json!({ "id": talk }),
    )
    .await;
    assert_eq!(one["rows"][0]["text"], "Lunch at one?");
    assert_eq!(one["other"]["id"], ayse_id.as_str());

    // The owner, and anybody else, is refused it as one that does not exist.
    let (status, refused) = ask(
        &fixture,
        &owner,
        "talk.one",
        serde_json::json!({ "id": talk }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (404, Some("talk.not_found"))
    );
    // Somebody who left is written to no more; what was written stays
    // readable to the one left.
    call(
        &fixture,
        &owner,
        "identity.disable",
        serde_json::json!({ "email": "mehmet@example.com" }),
    )
    .await;
    let (status, refused) = ask(
        &fixture,
        &ayse,
        "talk.write_to",
        serde_json::json!({ "to": mehmet_id, "text": "Still there?" }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("talk.not_open")),
        "{refused}"
    );
    let hers = call(&fixture, &ayse, "talk.mine", serde_json::json!({})).await;
    assert_eq!(hers["rows"][0]["open"], false);
    assert_eq!(hers["rows"][0]["last"], "Lunch at one?");
    // Nobody writes to themselves.
    let (status, refused) = ask(
        &fixture,
        &ayse,
        "talk.write_to",
        serde_json::json!({ "to": ayse_id, "text": "Me" }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (400, Some("talk.not_to_yourself"))
    );
}

#[tokio::test]
async fn the_owner_sets_the_years_within_the_law() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let years = call(&fixture, &owner, "talk.years", serde_json::json!({})).await;
    assert_eq!(years["pairs"], 2);
    assert_eq!(years["pairsMost"], 2);
    let least = years["recordsLeast"].as_i64().expect("a floor");
    assert!(least >= 1);
    call(
        &fixture,
        &owner,
        "talk.set_years",
        serde_json::json!({ "pairs": 1, "records": least }),
    )
    .await;
    for (pairs, records) in [(3, least), (2, least - 1)] {
        let (status, refused) = ask(
            &fixture,
            &owner,
            "talk.set_years",
            serde_json::json!({ "pairs": pairs, "records": records }),
        )
        .await;
        assert_eq!(
            (status, refused["code"].as_str()),
            (400, Some("talk.years_out_of_range"))
        );
    }
    // A staff member may not.
    let staff = fixture.joins(Role::Staff).await;
    let (status, _) = ask(
        &fixture,
        &staff,
        "talk.set_years",
        serde_json::json!({ "pairs": 1, "records": least }),
    )
    .await;
    assert_eq!(status, 403);
}

/// A group channel is messaging between colleagues, not a record: deleting
/// an account takes the words it wrote there too, its line saying they were
/// taken back, and leaves no name, mention or notice of the former colleague
/// (spec 178, B41).
#[tokio::test]
async fn a_deleted_account_s_channel_words_go_and_its_line_says_so() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let ayse = fixture.joins_as("ayse@example.com", Role::Staff).await;
    let mehmet = fixture.joins_as("mehmet@example.com", Role::Staff).await;
    let ayse_id = account(&fixture, &owner, "ayse@example.com").await;
    let mehmet_id = account(&fixture, &owner, "mehmet@example.com").await;

    let made = call(
        &fixture,
        &ayse,
        "talk.create_channel",
        serde_json::json!({ "name": "Operations", "kind": "team" }),
    )
    .await;
    let channel = made["channel"]["id"]
        .as_str()
        .expect("a channel")
        .to_string();
    call(
        &fixture,
        &mehmet,
        "talk.join_channel",
        serde_json::json!({ "id": channel }),
    )
    .await;
    call(
        &fixture,
        &ayse,
        "talk.channel_write",
        serde_json::json!({
            "id": channel,
            "text": "The truck left.",
            "mentions": [mehmet_id.clone()],
        }),
    )
    .await;
    // He answers her, naming her: his words about her stay after she goes.
    call(
        &fixture,
        &mehmet,
        "talk.channel_write",
        serde_json::json!({
            "id": channel,
            "text": "The keys are with me.",
            "mentions": [ayse_id.clone()],
        }),
    )
    .await;

    // She deletes her own account.
    let (status, body) = ask(
        &fixture,
        &ayse,
        "auth.delete_account",
        serde_json::json!({}),
    )
    .await;
    assert_eq!(status, 200, "{body}");

    // What she wrote goes with her; the channel keeps her line, taken back.
    let seen = call(
        &fixture,
        &mehmet,
        "talk.channel",
        serde_json::json!({ "id": channel }),
    )
    .await;
    let rows = seen["rows"].as_array().expect("rows");
    assert_eq!(rows.len(), 2, "{seen}");
    assert_eq!(rows[0]["text"], "The keys are with me.", "{seen}");
    assert_eq!(rows[0]["by"]["id"], mehmet_id.as_str(), "{seen}");
    assert_eq!(rows[0]["mine"], true, "{seen}");
    assert!(rows[1]["text"].is_null(), "{seen}");
    assert!(rows[1]["by"].is_null(), "{seen}");
    assert_eq!(rows[1]["takenBack"], true, "{seen}");
    assert!(
        !seen.to_string().contains("The truck left."),
        "the words went with her: {seen}"
    );

    // Her membership is gone, and no message still names her.
    assert!(!seen["members"].to_string().contains(&ayse_id), "{seen}");
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let mut response = handle
        .conn()
        .query(
            "SELECT VALUE array::len(mentions) FROM channel_message
                 WHERE channel = type::record('channel', $channel)",
        )
        .bind(("channel", channel.clone()))
        .await
        .expect("the mentions");
    let mentions: Vec<i64> = response.take(0).expect("the lengths");
    assert_eq!(mentions, vec![0, 0], "nobody is named any more");
    let channels = call(&fixture, &mehmet, "talk.channels", serde_json::json!({})).await;
    let row = channels["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .find(|row| row["id"] == channel.as_str())
        .expect("the channel")
        .clone();
    assert_eq!(row["mentions"], 0, "{row}");
}
