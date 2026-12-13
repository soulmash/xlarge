//! Every act on the sensitive list asks a person who has not proved themselves
//! in the last ten minutes to do so again (spec 178, task 3), whether it reads
//! or writes, and so does the export route that hands a takeout over:
//! an old owner session downloaded the whole workspace.
#![cfg(test)]

use axum::body::Body;
use axum::http::Request;
use xlarge_platform::clock::Clock;
use xlarge_platform::identity::{SENSITIVE_ACTIONS, STEP_UP_MINUTES};

use crate::walk_helpers::ready;

#[tokio::test]
async fn every_sensitive_act_asks_a_quiet_session_to_prove_itself_again() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    // The owner signed in, and then nothing was typed for longer than a
    // proof lasts.
    fixture
        .db
        .set_clock(Clock::Ahead(chrono::TimeDelta::minutes(
            STEP_UP_MINUTES + 1,
        )));

    for action in SENSITIVE_ACTIONS {
        let (status, refused) = fixture
            .post(
                serde_json::json!({ "surfaceId": "", "action": action, "context": {} }),
                Some(&owner),
            )
            .await;
        assert_eq!(status, 403, "{action}: {refused}");
        assert_eq!(
            refused["code"], "identity.step_up_needed",
            "{action}: {refused}"
        );
    }

    // The file route reads the takeout through the same action, and asks the
    // same question before a byte leaves.
    let (status, refused) = fixture
        .send_json(
            Request::builder()
                .uri("/api/v1/export/workspace.takeout_file?shape=file&about=any")
                .header("authorization", format!("Bearer {owner}"))
                .body(Body::empty())
                .expect("a request"),
        )
        .await;
    assert_eq!(status, 403, "{refused}");
    assert_eq!(refused["code"], "identity.step_up_needed", "{refused}");
    fixture.db.set_clock(Clock::System);
}
