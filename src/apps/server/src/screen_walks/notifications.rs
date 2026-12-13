//! The notifications page and the rules that decide what people are told.
#![cfg(test)]

use crate::walk_helpers::*;

/// The notifications page, through the door (spec 008): everything a
/// person was told, a notice opened goes where it points, and "mark all
/// read" says how many it marked, then that there was nothing left.
#[tokio::test]
async fn the_notifications_page_opens_a_notice_and_marks_everything_read() {
    let server = ready().await;
    let owner = server.owner().await;
    let handle = server.db.tenant(&server.tenant).await.expect("a handle");
    let me = identity::get_user(&handle, "owner@example.com")
        .await
        .expect("the owner");
    let mut raised = vec![];
    for code in ["stock.low", "calibration.overdue"] {
        let notice = xlarge_platform::notify::raise(
            &handle,
            xlarge_platform::notify::Message::to(
                xlarge_platform::notify::To::Person(me.id.clone()),
                code,
            )
            .pointing_at("screen:stock.list"),
        )
        .await
        .expect("raised")
        .expect("new");
        raised.push(notice.id);
    }

    let (status, screen) = server
        .post(server.action("screen:notify.page"), Some(&owner))
        .await;
    assert_eq!(status, 200, "{screen}");
    assert!(
        screen.to_string().contains("calibration.overdue"),
        "{screen}"
    );

    // Opened: read, and the answer says where it points.
    let (status, opened) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "notify.open",
                                "context": { "id": raised[0] } }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{opened}");
    assert_eq!(opened["next"]["screen"], "screen:stock.list", "{opened}");
    let (_, all) = server.post(server.action("notify.all"), Some(&owner)).await;
    let state = |id: &str| {
        all["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .find(|row| row["id"] == id)
            .map(|row| row["state"].clone())
    };
    assert_eq!(state(&raised[0]), Some(serde_json::json!("read")), "{all}");
    assert_eq!(
        state(&raised[1]),
        Some(serde_json::json!("unread")),
        "{all}"
    );

    // All of them: one was left, and then none.
    let (status, marked) = server
        .post(server.action("notify.read_all"), Some(&owner))
        .await;
    assert_eq!(status, 200, "{marked}");
    assert_eq!(marked["marked"], 1, "{marked}");
    assert_eq!(marked["said"]["code"], "notify.marked", "{marked}");
    let (_, again) = server
        .post(server.action("notify.read_all"), Some(&owner))
        .await;
    assert_eq!(again["marked"], 0, "{again}");
    assert_eq!(again["said"]["code"], "notify.marked_none", "{again}");

    // Somebody else's notice is not theirs to open.
    let staff = server.joins(Role::Staff).await;
    let (status, body) = server
        .post(
            serde_json::json!({ "surfaceId": "", "action": "notify.open",
                                "context": { "id": raised[1] } }),
            Some(&staff),
        )
        .await;
    assert_eq!(status, 404, "{body}");
}

#[tokio::test]
async fn the_rules_that_decide_what_people_are_told_are_rows() {
    let server = ready().await;
    let token = server.owner().await;

    let (status, body) = server
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "alerts.put_rule",
                "context": {
                    "key": "partners.unnamed",
                    "name": "Partners with no e-mail",
                    "query": "SELECT record::id(id) AS id, code FROM partner WHERE email IS NONE",
                    "code": "partners.no_email",
                    "level": "info",
                    "role": "manager"
                }
            }),
            Some(&token),
        )
        .await;
    assert_eq!(status, 200, "{body}");

    // A partner with no e-mail, and then the rules are run.
    let (status, _) = server
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "partners.create",
                "context": { "name": "Globex" }
            }),
            Some(&token),
        )
        .await;
    assert_eq!(status, 200);

    let (status, found) = server
        .post(server.action("alerts.evaluate"), Some(&token))
        .await;
    assert_eq!(status, 200, "{found}");
    // Globex, and the company's own partner, which also has no e-mail (spec
    // 189). Each match is its own notice.
    assert_eq!(found["raised"], 2, "{found}");

    // They are waiting on the bell, as a code rather than as a sentence.
    let (status, waiting) = server
        .post(server.action("notify.list"), Some(&token))
        .await;
    assert_eq!(status, 200, "{waiting}");
    let rows = waiting["rows"].as_array().expect("rows").clone();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row["code"] == "partners.no_email"));

    // Reading each one takes it off the bell.
    for row in &rows {
        let id = row["id"].as_str().expect("an id");
        let (status, _) = server
            .post(
                serde_json::json!({
                    "surfaceId": "",
                    "action": "notify.read",
                    "context": { "id": id }
                }),
                Some(&token),
            )
            .await;
        assert_eq!(status, 200);
    }
    let (_, waiting) = server
        .post(server.action("notify.list"), Some(&token))
        .await;
    assert!(waiting["rows"].as_array().expect("rows").is_empty());
}

#[tokio::test]
async fn writing_a_rule_is_administering_the_workspace() {
    // A rule is a query the server runs on a timer. Somebody who only does
    // the work may run the rules, and may not write one.
    let server = ready().await;
    let operator = server.joins(Role::Operator).await;
    let (status, body) = server
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "alerts.put_rule",
                "context": {
                    "key": "k", "name": "n", "code": "c",
                    "query": "SELECT record::id(id) AS id FROM partner"
                }
            }),
            Some(&operator),
        )
        .await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["params"]["permission"], "alerts.define");

    // Nor a manager: a rule's rows go to whoever it names, and a manager's
    // rule could name what only the owner may see.
    let manager = server.joins(Role::Manager).await;
    let (status, body) = server
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "alerts.put_rule",
                "context": {
                    "key": "k", "name": "n", "code": "c",
                    "query": "SELECT record::id(id) AS id FROM partner"
                }
            }),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 403, "{body}");

    let owner = server.owner().await;
    let (status, body) = server
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "alerts.put_rule",
                "context": {
                    "key": "k", "name": "n", "code": "c",
                    "query": "SELECT record::id(id) AS id FROM partner"
                }
            }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{body}");

    // And not even the owner may write one that shows how people sign in.
    let (status, body) = server
        .post(
            serde_json::json!({
                "surfaceId": "",
                "action": "alerts.put_rule",
                "context": {
                    "key": "k2", "name": "n", "code": "c",
                    "query": "SELECT email, password_hash FROM app_user"
                }
            }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body["code"], "notify.rule_reads_a_secret");
}

#[tokio::test]
async fn a_staff_member_may_read_their_bell_and_not_write_the_rules() {
    let server = ready().await;
    let staff = server.joins(Role::Staff).await;

    let (status, _) = server
        .post(server.action("notify.list"), Some(&staff))
        .await;
    assert_eq!(status, 200, "their own bell is theirs");

    let (status, body) = server
        .post(server.action("alerts.evaluate"), Some(&staff))
        .await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["code"], "action.not_allowed");
}
