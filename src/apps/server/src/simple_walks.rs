//! The menu's default and a person's own choice of it (spec 153).
#![cfg(test)]

use xlarge_platform::audit;
use xlarge_platform::identity::{self, Role};

use crate::walk_helpers::*;

fn ask(action: &str, context: serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "surfaceId": "", "action": action, "context": context })
}

#[tokio::test]
async fn the_owner_sets_the_default_and_a_tap_is_not_overwritten() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let manager = fixture.joins(Role::Manager).await;
    let operator = fixture.joins(Role::Operator).await;

    // A workspace being born opens on simple, for anyone who has not tapped.
    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&owner))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["menuMode"], "simple");
    let (status, listed) = fixture
        .post(
            ask("workspace.modules", serde_json::json!({})),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{listed}");
    assert_eq!(listed["menuDefault"], "simple");

    // A manager reads the screen and is drawn no line. An operator does not
    // open it. Neither may set the default.
    let (status, screen) = fixture
        .post(
            ask("screen:workspace.modules", serde_json::json!({})),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{screen}");
    assert!(
        screen.to_string().contains("workspace.set_menu_mode"),
        "{screen}"
    );
    let (status, screen) = fixture
        .post(
            ask("screen:workspace.modules", serde_json::json!({})),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{screen}");
    assert!(
        !screen.to_string().contains("workspace.set_menu_mode"),
        "{screen}"
    );
    let (status, refused) = fixture
        .post(
            ask(
                "workspace.set_menu_mode",
                serde_json::json!({ "mode": "advanced" }),
            ),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 403, "{refused}");
    let (status, refused) = fixture
        .post(
            ask("workspace.modules", serde_json::json!({})),
            Some(&operator),
        )
        .await;
    assert_eq!(status, 403, "{refused}");
    let (status, refused) = fixture
        .post(
            ask(
                "workspace.set_menu_mode",
                serde_json::json!({ "mode": "advanced" }),
            ),
            Some(&operator),
        )
        .await;
    assert_eq!(status, 403, "{refused}");
    let (status, refused) = fixture
        .post(
            ask(
                "workspace.set_menu_mode",
                serde_json::json!({ "mode": "sideways" }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 400, "{refused}");
    assert_eq!(refused["code"], "action.bad_input");

    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let before = audit::all(&handle).await.expect("the chain").len();

    // The owner's change is in the chain. Someone who never tapped follows it.
    let (status, set) = fixture
        .post(
            ask(
                "workspace.set_menu_mode",
                serde_json::json!({ "mode": "advanced" }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{set}");
    assert_eq!(set["mode"], "advanced");
    assert!(set.get("unchanged").is_none(), "{set}");
    let chain = audit::all(&handle).await.expect("the chain");
    let entry = chain
        .iter()
        .find(|entry| entry.action == "workspace.set_menu_mode")
        .expect("the default is in the chain");
    assert_eq!(entry.before.as_ref().expect("a before")["mode"], "simple");
    assert_eq!(entry.after.as_ref().expect("an after")["mode"], "advanced");
    let (status, shell) = fixture
        .post(
            ask("shell.describe", serde_json::json!({})),
            Some(&operator),
        )
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["menuMode"], "advanced");

    // The person's tap is not in the chain, and a later default does not
    // overwrite it. Someone who never tapped follows the new default.
    let (status, tap) = fixture
        .post(
            ask("shell.set_mode", serde_json::json!({ "mode": "simple" })),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{tap}");
    assert_eq!(tap["mode"], "simple");
    assert_eq!(tap["preference"], true);
    let chain = audit::all(&handle).await.expect("the chain");
    assert!(
        chain.iter().all(|entry| entry.action != "shell.set_mode"),
        "a person's tap is in the chain"
    );
    let again = fixture
        .sign_in("manager@example.com", "a long enough password for anyone")
        .await;
    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&again))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["menuMode"], "simple");

    let (status, set) = fixture
        .post(
            ask(
                "workspace.set_menu_mode",
                serde_json::json!({ "mode": "simple" }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{set}");
    assert_eq!(set["mode"], "simple");
    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&manager))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(
        shell["menuMode"], "simple",
        "the tap still says simple, which is also the new default"
    );
    // Move the default the other way. The tap stays; the operator follows.
    let (status, set) = fixture
        .post(
            ask(
                "workspace.set_menu_mode",
                serde_json::json!({ "mode": "advanced" }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{set}");
    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&manager))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(
        shell["menuMode"], "simple",
        "a later default does not overwrite a tap"
    );
    let (status, shell) = fixture
        .post(
            ask("shell.describe", serde_json::json!({})),
            Some(&operator),
        )
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["menuMode"], "advanced");
    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&owner))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["menuMode"], "advanced", "the owner never tapped");

    // The same default again changes nothing and adds no entry.
    let so_far = audit::all(&handle).await.expect("the chain").len();
    let (status, same) = fixture
        .post(
            ask(
                "workspace.set_menu_mode",
                serde_json::json!({ "mode": "advanced" }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{same}");
    assert_eq!(same["unchanged"], true);
    assert_eq!(audit::all(&handle).await.expect("the chain").len(), so_far);
    assert!(so_far > before);

    // Erasure takes the tap with the person.
    let users = identity::list_users(&handle).await.expect("the people");
    let id = users
        .iter()
        .find(|user| user.email == "manager@example.com")
        .expect("the manager")
        .id
        .clone();
    assert_eq!(
        simple_choice(&handle, &id).await,
        Some("simple".to_string())
    );
    identity::delete_account(&handle, &id)
        .await
        .expect("erased");
    assert_eq!(simple_choice(&handle, &id).await, None);
}

async fn simple_choice(handle: &xlarge_platform::db::Handle, user: &str) -> Option<String> {
    xlarge_platform::simple::choice_of(handle, user)
        .await
        .expect("the choice")
        .map(|mode| mode.as_str().to_string())
}

/// One number per person per screen (spec 153). Opening the screen itself
/// does not write it: the count is a later call. Another person does not see
/// it, the chain does not hold it, and erasure takes it with the person.
#[tokio::test]
async fn opening_a_screen_counts_for_that_person_and_erasure_removes_it() {
    let fixture = ready().await;
    let owner = fixture.owner().await;
    let manager = fixture.joins(Role::Manager).await;
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");

    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&manager))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["opened"], serde_json::json!([]));

    // The screen's own request is the one it always made. The count is not
    // part of it.
    let (status, screen) = fixture
        .post(
            ask("screen:partners.list", serde_json::json!({})),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{screen}");
    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&manager))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["opened"], serde_json::json!([]));

    let before = audit::all(&handle).await.expect("the chain");

    let (status, noted) = fixture
        .post(
            ask(
                "shell.opened",
                serde_json::json!({ "screen": "screen:partners.list" }),
            ),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{noted}");
    assert_eq!(noted["preference"], true);
    assert_eq!(noted["screen"], "partners.list");
    assert_eq!(noted["count"], 1);

    let (status, again) = fixture
        .post(
            ask(
                "shell.opened",
                serde_json::json!({ "screen": "partners.list" }),
            ),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{again}");
    assert_eq!(again["count"], 2);

    let (status, other) = fixture
        .post(
            ask(
                "shell.opened",
                serde_json::json!({ "screen": "workspace.modules" }),
            ),
            Some(&owner),
        )
        .await;
    assert_eq!(status, 200, "{other}");
    assert_eq!(other["count"], 1);

    // A name that is not a screen is not stored, and adds no chain entry.
    let (status, junk) = fixture
        .post(
            ask(
                "shell.opened",
                serde_json::json!({ "screen": "partners.not_a_screen" }),
            ),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{junk}");
    assert_eq!(junk["unchanged"], true);
    let (status, junk) = fixture
        .post(
            ask("shell.opened", serde_json::json!({ "screen": "sideways" })),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{junk}");
    assert_eq!(junk["unchanged"], true);

    let chain = audit::all(&handle).await.expect("the chain");
    assert!(
        chain.iter().all(|entry| entry.action != "shell.opened"),
        "a count is in the chain"
    );
    assert_eq!(chain.len(), before.len());

    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&manager))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(
        shell["opened"],
        serde_json::json!([{ "screen": "partners.list", "count": 2 }])
    );
    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&owner))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(
        shell["opened"],
        serde_json::json!([{ "screen": "workspace.modules", "count": 1 }]),
        "another person does not see the first number"
    );

    let users = identity::list_users(&handle).await.expect("the people");
    let id = users
        .iter()
        .find(|user| user.email == "manager@example.com")
        .expect("the manager")
        .id
        .clone();
    identity::delete_account(&handle, &id)
        .await
        .expect("erased");
    assert_eq!(
        xlarge_platform::simple::opened_by(&handle, &id)
            .await
            .expect("the counts"),
        Vec::new()
    );
    let owner_id = users
        .iter()
        .find(|user| user.email == "owner@example.com")
        .expect("the owner")
        .id
        .clone();
    let kept = xlarge_platform::simple::opened_by(&handle, &owner_id)
        .await
        .expect("the owner's counts");
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].screen, "workspace.modules");
    assert_eq!(kept[0].count, 1);
}

/// Stars are this person's list. Unknown screens are dropped. The chain does
/// not record the pin. Erasure removes the row with the account.
#[tokio::test]
async fn stars_follow_the_person_and_erasure_removes_them() {
    let fixture = ready().await;
    fixture.without_verticals().await;
    let owner = fixture.owner().await;
    let manager = fixture.joins(Role::Manager).await;
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let before = audit::all(&handle).await.expect("the chain").len();

    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&manager))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["stars"], serde_json::json!([]));
    assert_eq!(shell["starsKept"], serde_json::json!(false));
    // No module of the core declares a home screen, so a workspace of no
    // kind is suggested nothing (spec 207 step 1.3; the door's own tests
    // walk a menu that has home screens).
    assert_eq!(shell["suggested"], serde_json::json!([]));

    let (status, pinned) = fixture
        .post(
            ask(
                "shell.set_stars",
                serde_json::json!({
                    "screens": [
                        "screen:partners.list",
                        "partners.list",
                        "not a screen",
                        "shell.dashboard",
                    ]
                }),
            ),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{pinned}");
    assert_eq!(pinned["preference"], true);
    assert_eq!(
        pinned["stars"],
        serde_json::json!(["partners.list", "shell.dashboard"])
    );

    let (status, junk) = fixture
        .post(
            ask(
                "shell.set_stars",
                serde_json::json!({ "screens": ["sideways"] }),
            ),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{junk}");
    assert_eq!(junk["preference"], true);
    assert_eq!(junk["stars"], serde_json::json!([]));

    let chain = audit::all(&handle).await.expect("the chain");
    assert!(
        chain.iter().all(|entry| entry.action != "shell.set_stars"),
        "a star is in the chain"
    );
    assert_eq!(chain.len(), before);

    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&manager))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["stars"], serde_json::json!([]));
    assert_eq!(shell["starsKept"], serde_json::json!(true));
    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&owner))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(
        shell["starsKept"],
        serde_json::json!(false),
        "another person has no row"
    );

    let users = identity::list_users(&handle).await.expect("the people");
    let id = users
        .iter()
        .find(|user| user.email == "manager@example.com")
        .expect("the manager")
        .id
        .clone();
    // Put a real list back, then erase the account, and the list goes with it.
    let (status, pinned) = fixture
        .post(
            ask(
                "shell.set_stars",
                serde_json::json!({ "screens": ["partners.list"] }),
            ),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{pinned}");
    identity::delete_account(&handle, &id)
        .await
        .expect("erased");
    assert_eq!(
        xlarge_platform::simple::stars_of(&handle, &id)
            .await
            .expect("the stars"),
        None
    );
}

/// The short tour (spec 153): a new person is shown it once, Help still has
/// the steps, and the chain does not record the mark.
#[tokio::test]
async fn a_new_person_is_shown_the_tour_once() {
    let fixture = ready().await;
    fixture.without_verticals().await;
    let manager = fixture.joins(Role::Manager).await;
    let handle = fixture.db.tenant(&fixture.tenant).await.expect("a handle");
    let before = audit::all(&handle).await.expect("the chain").len();

    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&manager))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["tourDue"], true);
    // A menu with no home screen gets the general four.
    assert_eq!(
        shell["tour"],
        serde_json::json!([
            { "step": "shell.tour.switch" },
            { "step": "shell.tour.search" },
            { "step": "shell.tour.show_all" },
            { "step": "shell.tour.bubble" },
        ])
    );

    let (status, seen) = fixture
        .post(
            ask("shell.seen_tour", serde_json::json!({})),
            Some(&manager),
        )
        .await;
    assert_eq!(status, 200, "{seen}");
    assert_eq!(seen["preference"], true);
    assert_eq!(seen["seen"], true);

    let (status, shell) = fixture
        .post(ask("shell.describe", serde_json::json!({})), Some(&manager))
        .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["tourDue"], false);
    assert_eq!(
        shell["tour"].as_array().map(Vec::len),
        Some(4),
        "Help still has the steps"
    );

    let chain = audit::all(&handle).await.expect("the chain");
    assert!(
        chain.iter().all(|entry| entry.action != "shell.seen_tour"),
        "the mark is in the chain"
    );
    assert_eq!(chain.len(), before);

    let id = identity::list_users(&handle)
        .await
        .expect("the people")
        .iter()
        .find(|user| user.email == "manager@example.com")
        .expect("the manager")
        .id
        .clone();
    identity::delete_account(&handle, &id)
        .await
        .expect("erased");
    assert!(
        xlarge_platform::simple::tour_due(&handle, &id)
            .await
            .expect("due"),
        "erasure takes the mark with the person"
    );
}

/// Ending a demo drops the sandbox, and the counts in it (spec 153).
#[tokio::test]
async fn ending_a_demo_removes_the_count_with_the_sandbox() {
    let (router, db, _files) = many_at(Some(1)).await;
    let (status, made) = http(
        &router,
        "POST",
        "lab.test",
        "/api/v1/demo",
        None,
        Some(serde_json::json!({ "kind": "general" })),
    )
    .await;
    assert_eq!(status, 200, "{made}");
    let host = made["host"].as_str().expect("a host").to_string();
    let session = made["session"].as_str().expect("a session").to_string();
    let key = host.trim_end_matches(".lab.test").replace('-', "_");

    let (status, noted) = at(
        &router,
        &host,
        "shell.opened",
        serde_json::json!({ "screen": "partners.list" }),
        Some(&session),
    )
    .await;
    assert_eq!(status, 200, "{noted}");
    assert_eq!(noted["count"], 1);
    let (status, shell) = at(
        &router,
        &host,
        "shell.describe",
        serde_json::json!({}),
        Some(&session),
    )
    .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(
        shell["opened"],
        serde_json::json!([{ "screen": "partners.list", "count": 1 }])
    );
    // A sandbox is a workspace being born, so the visitor opens on Basit and
    // is shown the tour once. Help still has the steps after they have seen it.
    assert_eq!(shell["menuMode"], "simple");
    assert_eq!(shell["tourDue"], true);
    assert_eq!(shell["tour"].as_array().map(Vec::len), Some(4));
    let (status, seen) = at(
        &router,
        &host,
        "shell.seen_tour",
        serde_json::json!({}),
        Some(&session),
    )
    .await;
    assert_eq!(status, 200, "{seen}");
    let (status, shell) = at(
        &router,
        &host,
        "shell.describe",
        serde_json::json!({}),
        Some(&session),
    )
    .await;
    assert_eq!(status, 200, "{shell}");
    assert_eq!(shell["tourDue"], false);
    assert_eq!(
        shell["tour"].as_array().map(Vec::len),
        Some(4),
        "Help still has the steps"
    );

    let tenant = TenantId::parse(&key).expect("a key");
    let handle = db.tenant(&tenant).await.expect("the sandbox");
    let (status, pinned) = at(
        &router,
        &host,
        "shell.set_stars",
        serde_json::json!({ "screens": ["partners.list"] }),
        Some(&session),
    )
    .await;
    assert_eq!(status, 200, "{pinned}");
    assert_eq!(pinned["stars"], serde_json::json!(["partners.list"]));

    let mut response = handle
        .conn()
        .query("SELECT screen, times FROM screen_open")
        .await
        .expect("the rows");
    let rows: Vec<serde_json::Value> = response.take(0).expect("rows");
    assert_eq!(rows.len(), 1, "{rows:?}");
    let mut response = handle
        .conn()
        .query("SELECT screens FROM menu_star")
        .await
        .expect("the stars");
    let stars: Vec<serde_json::Value> = response.take(0).expect("rows");
    assert_eq!(stars.len(), 1, "{stars:?}");

    // The visitor's own tap is kept in the sandbox, with the count and the stars.
    let (status, tap) = at(
        &router,
        &host,
        "shell.set_mode",
        serde_json::json!({ "mode": "advanced" }),
        Some(&session),
    )
    .await;
    assert_eq!(status, 200, "{tap}");
    assert_eq!(tap["mode"], "advanced");
    let mut response = handle
        .conn()
        .query("SELECT mode FROM menu_choice")
        .await
        .expect("the choice");
    let choice: Vec<serde_json::Value> = response.take(0).expect("rows");
    assert_eq!(choice.len(), 1, "{choice:?}");

    let (status, ended) = http(
        &router,
        "POST",
        &host,
        "/api/v1/demo/end",
        Some(&session),
        None,
    )
    .await;
    assert_eq!(status, 200, "{ended}");
    assert!(
        xlarge_platform::tenant::get(&db, &key).await.is_err(),
        "the sandbox, and the count in it, are gone"
    );
    let (status, _) = at(
        &router,
        &host,
        "shell.describe",
        serde_json::json!({}),
        Some(&session),
    )
    .await;
    assert_ne!(status, 200);
}

async fn http(
    router: &Router,
    method: &str,
    host: &str,
    path: &str,
    token: Option<&str>,
    body: Option<serde_json::Value>,
) -> (u16, serde_json::Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("host", host)
        .header("content-type", "application/json");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = router
        .clone()
        .oneshot(
            request
                .body(Body::from(
                    body.map(|value| value.to_string()).unwrap_or_default(),
                ))
                .expect("a request"),
        )
        .await
        .expect("a response");
    let status = response.status().as_u16();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 22)
        .await
        .expect("a body");
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}
