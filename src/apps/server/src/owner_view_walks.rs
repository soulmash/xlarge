//! The owner looking without changing, and the owner's note on a module's
//! screens, walked through the door (spec 131): in the owner's view a write is
//! refused and no write is drawn, the way back is on every screen, and back,
//! the same write passes; another session of the same owner never was
//! looking; a note on partners is at the top of its screens for the managers
//! and not for staff.
#![cfg(test)]

use serde_json::{Value, json};
use xlarge_platform::identity::Role;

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

/// A screen as the door draws it, as text, to look for what is on it.
async fn screen(fixture: &Fixture, token: &str, name: &str) -> String {
    let drawn = call(fixture, token, &format!("screen:{name}"), json!({})).await;
    drawn.to_string()
}

#[tokio::test]
async fn in_the_owner_s_view_a_write_is_refused_and_none_drawn_until_switched_back() {
    let server = ready().await;
    let owner = server.owner().await;
    let elsewhere = server.owner().await;
    call(
        &server,
        &owner,
        "partners.create",
        json!({ "name": "Before" }),
    )
    .await;
    let list = screen(&server, &owner, "partners.list").await;
    assert!(
        list.contains("screen:partners.form"),
        "the way to the form is drawn before: {list}"
    );

    // A manager may not look the owner's way.
    let manager = server.joins(Role::Manager).await;
    let (status, refused) = ask(&server, &manager, "auth.view_only", json!({})).await;
    assert_eq!(status, 403, "{refused}");

    call(&server, &owner, "auth.view_only", json!({})).await;
    let (status, refused) = ask(
        &server,
        &owner,
        "partners.create",
        json!({ "name": "During" }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (403, Some("identity.view_only")),
        "{refused}"
    );
    let viewing = call(&server, &owner, "auth.viewing", json!({})).await;
    assert_eq!(viewing["viewOnly"], true);
    // No write is drawn, and the way back is on the screen.
    let list = screen(&server, &owner, "partners.list").await;
    assert!(
        !list.contains("screen:partners.form"),
        "no write drawn: {list}"
    );
    assert!(
        list.contains("shell.text.view_only") && list.contains("auth.change_again"),
        "{list}"
    );
    // Reading still reads.
    let rows = call(&server, &owner, "partners.list", json!({})).await;
    assert!(rows["rows"].as_array().is_some_and(|rows| !rows.is_empty()));
    // The owner's other session was never looking.
    call(
        &server,
        &elsewhere,
        "partners.create",
        json!({ "name": "Elsewhere" }),
    )
    .await;

    // Switched back, the same write passes, and the way back is gone.
    call(&server, &owner, "auth.change_again", json!({})).await;
    call(
        &server,
        &owner,
        "partners.create",
        json!({ "name": "After" }),
    )
    .await;
    let list = screen(&server, &owner, "partners.list").await;
    assert!(
        list.contains("screen:partners.form") && !list.contains("shell.text.view_only"),
        "{list}"
    );
}

#[tokio::test]
async fn a_note_on_a_module_is_on_its_screens_for_whom_it_is_for() {
    let server = ready().await;
    let owner = server.owner().await;
    let manager = server.joins(Role::Manager).await;
    let staff = server.joins(Role::Staff).await;
    // Only the owner writes one, on a module the workspace has.
    let (status, _) = ask(
        &server,
        &manager,
        "module_notes.write",
        json!({ "module": "partners", "text": "Not mine", "audience": "everybody" }),
    )
    .await;
    assert_eq!(status, 403);
    let (status, refused) = ask(
        &server,
        &owner,
        "module_notes.write",
        json!({ "module": "telepathy", "text": "Nowhere", "audience": "everybody" }),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (404, Some("module_notes.no_such_module")),
        "{refused}"
    );

    let note = call(
        &server,
        &owner,
        "module_notes.write",
        json!({ "module": "partners", "text": "Call new suppliers back within a day",
                "audience": "managers" }),
    )
    .await;
    assert_eq!(note["version"], 1);
    let said = "Call new suppliers back within a day";
    assert!(
        screen(&server, &manager, "partners.list")
            .await
            .contains(said)
    );
    assert!(
        screen(&server, &owner, "partners.list")
            .await
            .contains(said)
    );
    assert!(
        !screen(&server, &staff, "partners.list")
            .await
            .contains(said)
    );
    // Not on another module's screens.
    assert!(
        !screen(&server, &manager, "employees.list")
            .await
            .contains(said)
    );

    // Rewritten at the version read, for the owner alone.
    let (status, stale) = ask(
        &server,
        &owner,
        "module_notes.write",
        json!({ "module": "partners", "text": "Stale", "audience": "owner", "version": 7 }),
    )
    .await;
    assert_eq!(
        (status, stale["code"].as_str()),
        (400, Some("module_notes.stale")),
        "{stale}"
    );
    call(
        &server,
        &owner,
        "module_notes.write",
        json!({ "module": "partners", "text": "Only for me", "audience": "owner", "version": 1 }),
    )
    .await;
    assert!(
        !screen(&server, &manager, "partners.list")
            .await
            .contains("Only for me")
    );
    assert!(
        screen(&server, &owner, "partners.list")
            .await
            .contains("Only for me")
    );
    call(
        &server,
        &owner,
        "module_notes.remove",
        json!({ "id": "partners", "version": 2 }),
    )
    .await;
    assert!(
        !screen(&server, &owner, "partners.list")
            .await
            .contains("Only for me")
    );
}
